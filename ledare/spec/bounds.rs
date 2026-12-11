// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The units of a limit's bounds (decisions/specs.md, "A band about a
//! target states its kind, ..."), which the spec checker holds a spec to
//! where it knows them, the runner's planning where a target's files fix
//! them, and the expectation core where it makes a limit, so that all three
//! refuse alike and in one wording: a range's upper bound converts into its
//! lower bound's unit within its kind; a band is of a kind that its target
//! takes, its tolerance in a unit that the band takes about it; and a value
//! or a target of a compound unit with a logarithmic part takes no band. And
//! what a statistic and a reduction of several values take of their kind,
//! which the checker, the runner and the core refuse alike too: no `mean`,
//! `sigma`, sensitivity, `sum` or `peak_to_peak` of values in dB, of levels
//! or of a compound unit with a logarithmic part, and no `geometric_mean`
//! or `geometric_sigma` of a temperature in `degC` or a compound unit with
//! a logarithmic part (`statistic_unit`, `reduction_unit`); no statistic
//! converted to one (`converted_unit`); no spread negated
//! (`never_negated`); and what an arithmetic statistic takes
//! (`NOTHING_ELSE`) and a geometric one (`GEOMETRIC_TAKES`), each step of
//! which `arithmetic` defines once for the checker and the core.

use std::fmt;

pub mod arithmetic;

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

/// What converts between a value in `value_unit` and a limit's bound in
/// `bound_unit`, which no comparison relates, where one is a value in dB and
/// the other of no dimension, a ratio's linear value or a bare number, which
/// are one, as like units cancel; None of any other pair. A value in dB and
/// a linear value share no comparison, as dB doesn't say whether its ratio
/// is of amplitudes or of powers.
pub fn decibels_apart(value_unit: &str, bound_unit: &str) -> Option<String> {
    let decibels = |unit: &str| {
        quantity::unspecified_ratio_level(unit) == Ok(true)
            && logarithmic_compound(unit) == Ok(false)
    };
    let ratio = |unit: &str| quantity::is_ratio(unit) == Ok(true);
    if decibels(value_unit) && ratio(bound_unit) {
        return Some(format!(
            "a number, or any value of no dimension, is linear, which a value in {value_unit} \
             isn't compared with: state the limit in {value_unit}, as q(\"60 {value_unit}\"), or \
             convert a ratio, as amplitude_db(x) or power_db(x) states one in {value_unit}, of \
             amplitudes or of powers"
        ));
    }
    if decibels(bound_unit) && ratio(value_unit) {
        return Some(
            "a value in dB and a linear value aren't compared: amplitude_db(x) or power_db(x) \
             states a ratio in dB, and amplitude_ratio(g) or power_ratio(g) a value in dB as a \
             ratio, of amplitudes or of powers"
                .to_string(),
        );
    }
    None
}

/// What a value in `unit` is, of the kinds that a statistic and a
/// reduction tell apart: a ratio in dB, a level against a reference and its
/// linear unit, a compound unit with a logarithmic part, or none of them.
enum Logarithmic {
    Decibels,
    Level(String),
    Compound,
}

fn logarithmic(unit: &str) -> Result<Option<Logarithmic>, quantity::Error> {
    if logarithmic_compound(unit)? {
        return Ok(Some(Logarithmic::Compound));
    }
    if quantity::kind(unit)? != "level" {
        return Ok(None);
    }
    if quantity::unspecified_ratio_level(unit)? {
        return Ok(Some(Logarithmic::Decibels));
    }
    Ok(Some(Logarithmic::Level(quantity::normative(unit)?)))
}

/// The geometric mean of Monte Carlo samples, the mean of their
/// logarithms, in their unit.
pub const GEOMETRIC_MEAN: &str = "geometric_mean";

/// The geometric standard deviation of Monte Carlo samples, the standard
/// deviation of their logarithms, a factor.
pub const GEOMETRIC_SIGMA: &str = "geometric_sigma";

/// Whether `statistic` is a geometric one, of its samples' logarithms
/// (decisions/specs.md, "A geometric statistic is the mean or the standard
/// deviation of its samples' logarithms, ...").
pub fn geometric(statistic: &str) -> bool {
    matches!(statistic, GEOMETRIC_MEAN | GEOMETRIC_SIGMA)
}

/// What an arithmetic statistic's arithmetic takes, `mean`'s and
/// `sigma`'s, which the checker and the core refuse alike in these words:
/// none of the others' meaning, nothing divided by one, and no two
/// statistics combined.
pub const NOTHING_ELSE: &str = "an estimate scales by a number, multiplies and divides by a number or a quantity, shifts by either, takes its absolute value and converts, to(..., \"<unit>\"): nothing else of it means anything, as nothing divides by it and no two statistics combine";

/// What a geometric statistic's arithmetic takes, its list, which the
/// checker and the core hold alike and every refusal of its arithmetic
/// ends with: a geometric sigma's power by a positive number, and nothing
/// else of either.
pub const GEOMETRIC_TAKES: &str = "a geometric statistic takes one piece of arithmetic, a power of geometric_sigma(...) by a positive number, as geometric_sigma(x) ** 3 for three sigma; geometric_mean(...) takes none, nor abs(...) or to(...), as a limit of its kind holds it in the limit's unit";

/// What a geometric statistic's arithmetic refuses: the operation that a
/// refusal names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GeometricStep {
    /// A product or a quotient with a number, which of a factor would scale
    /// it: `3 * geometric_sigma(x)`.
    Scale,
    /// A product or a quotient with a quantity.
    Product,
    /// A sum or a difference, with a number or a quantity.
    Shift,
    /// `-x`.
    Negate,
    /// `abs(x)`.
    Absolute,
    /// `to(x, "unit")`.
    State,
    /// A power: of a geometric mean, or by what isn't a number.
    Power,
    /// A power by a geometric statistic.
    Exponent,
    /// A function's call, as `min(...)` or `amplitude_db(...)`, but `abs`.
    Call,
    /// A power by a number that isn't positive and finite.
    NotPositive,
    /// An operation of two statistics.
    Combine,
}

/// Why a geometric statistic, a spread (`geometric_sigma`) where `spread`
/// says so, else a mean, takes `step`, in the words that the checker and
/// the core share, which end with what it takes (`GEOMETRIC_TAKES`).
pub fn geometric_refusal(step: GeometricStep, spread: bool) -> String {
    let it = if spread {
        "a geometric sigma"
    } else {
        "geometric_mean(...)"
    };
    let lead = match step {
        GeometricStep::Scale if spread => {
            "a geometric sigma is a factor, and n sigma of it is its power by n, not its product \
             with n"
                .to_string()
        }
        GeometricStep::NotPositive => {
            "a geometric sigma's power is by a positive finite number, as a negative one would \
             make every spread a factor under 1 and 0 would leave none"
                .to_string()
        }
        GeometricStep::Combine => "two statistics don't combine".to_string(),
        GeometricStep::Scale | GeometricStep::Product => {
            format!("{it} takes no product or quotient")
        }
        GeometricStep::Shift => format!("{it} takes no sum or difference"),
        GeometricStep::Negate => format!("{it} isn't negated"),
        GeometricStep::Absolute => format!("{it} takes no absolute value"),
        GeometricStep::State => format!("{it} takes no to(...)"),
        GeometricStep::Power if spread => {
            "a geometric sigma's power is by a number, not by a quantity or a statistic".to_string()
        }
        GeometricStep::Power => format!("{it} takes no power"),
        GeometricStep::Exponent => format!("{it} is no exponent"),
        GeometricStep::Call => format!("{it} is no function's argument"),
    };
    format!("{lead}: {GEOMETRIC_TAKES}")
}

/// Refuses a statistic of samples, `statistic`, `mean`, `sigma` or a
/// sensitivity to a gradient, of samples in `unit` where it is a value in
/// dB, a level or a compound unit with a logarithmic part: `mean` and
/// `sigma` are the arithmetic mean and the standard deviation, which a
/// value that composes by ratio takes none of, and a sensitivity of one
/// would be in a compound unit with a logarithmic part, which no arithmetic
/// makes (decisions/specs.md, "A statistic is of quantities, ..."). A
/// geometric statistic, `geometric_mean` or `geometric_sigma`, takes
/// linear samples, samples in dB and levels, which their logarithms are,
/// and refuses a temperature in `degC`, whose ratio depends on where its
/// zero is, and a compound unit with a logarithmic part (`geometric`). Each
/// refusal says what to write; the checker, the runner and the core refuse
/// alike.
pub fn statistic_unit(statistic: &str, unit: &str) -> Result<(), Refused> {
    if geometric(statistic) {
        return geometric_unit(statistic, unit);
    }
    let Some(kind) = logarithmic(unit)? else {
        return Ok(());
    };
    let why = match (statistic, kind) {
        (_, Logarithmic::Compound) => format!(
            "{statistic}(...) takes no samples in {unit}, a compound unit with a logarithmic \
             part, as no statistic or sensitivity does"
        ),
        ("mean", Logarithmic::Decibels) => format!(
            "mean(...) is the arithmetic mean, and samples in {unit} are ratios written as their \
             logarithms, which compose by ratio: mean(amplitude_ratio(x)) or \
             mean(power_ratio(x)) is the mean of their ratios, and geometric_mean(x) the mean of \
             their {unit}"
        ),
        ("sigma", Logarithmic::Decibels) => format!(
            "sigma(...) is the standard deviation, and samples in {unit} are ratios written as \
             their logarithms, which compose by ratio: sigma(amplitude_ratio(x)) or \
             sigma(power_ratio(x)) is the spread of their ratios, and geometric_sigma(x) the \
             spread of their {unit}"
        ),
        (_, Logarithmic::Decibels) => format!(
            "{statistic}(...) of samples in {unit} would be in a compound unit with a logarithmic \
             part, which no arithmetic makes: take it of their ratios, \
             {statistic}(amplitude_ratio(x)) or {statistic}(power_ratio(x))"
        ),
        ("mean", Logarithmic::Level(linear)) => format!(
            "mean(...) is the arithmetic mean, and samples in {unit} are levels, which compose \
             by ratio: mean(to(x, \"{linear}\")) is the mean of their values in {linear}, and \
             geometric_mean(x) the mean of their figures in {unit}"
        ),
        ("sigma", Logarithmic::Level(linear)) => format!(
            "sigma(...) is the standard deviation, and samples in {unit} are levels, which \
             compose by ratio: sigma(to(x, \"{linear}\")) is the spread of their values in \
             {linear}, and geometric_sigma(x) the spread of their figures in {unit}"
        ),
        (_, Logarithmic::Level(linear)) => format!(
            "{statistic}(...) of samples in {unit}, levels, would be in a compound unit with a \
             logarithmic part, which no arithmetic makes: take it of their values in {linear}, \
             {statistic}(to(x, \"{linear}\"))"
        ),
    };
    Err(Refused::Rule(why))
}

/// Refuses `unit` as the unit that a statistic of Monte Carlo samples is
/// converted into, `to(statistic, "unit")`, where it is in dB, a level or a
/// compound unit with a logarithmic part: a statistic's arithmetic is
/// linear, of its estimate and its bounds, so that a spread converted to
/// dBm would be the level of a difference, and a bound below zero would
/// have none. A level's refusal names its linear unit, in which a limit in
/// the level holds the statistic as it stands. A conversion's step of the
/// one definition of a statistic's arithmetic refuses it so, for the
/// checker and the core alike (`arithmetic::step`), though the quantity
/// crate would convert a value in `W` to `dBm`.
pub fn converted_unit(unit: &str) -> Result<(), Refused> {
    let Some(kind) = logarithmic(unit)? else {
        return Ok(());
    };
    let instead = match kind {
        Logarithmic::Level(linear) => format!(
            "hold it in its linear unit, {linear}, to a limit in {unit}, which holds it as it \
             stands"
        ),
        Logarithmic::Decibels | Logarithmic::Compound => {
            "convert it to a linear unit, as \"1\" or \"%\"".to_string()
        }
    };
    Err(Refused::Rule(format!(
        "a statistic is linear, and converts to no unit that composes by ratio or takes no \
         arithmetic, as {unit}: {instead}"
    )))
}

/// Refuses a geometric statistic, `statistic`, of samples in `unit`, where
/// it takes none: a temperature in `degC`, as a ratio of temperatures in
/// `degC` depends on where their zero is, and a compound unit with a
/// logarithmic part, which takes no arithmetic. What it is of each sample's
/// value, positive and finite of a linear one and finite of one in dB or a
/// level, the core holds when the run has them (`statistics`).
fn geometric_unit(statistic: &str, unit: &str) -> Result<(), Refused> {
    if logarithmic_compound(unit)? {
        return Err(Refused::Rule(format!(
            "{statistic}(...) takes no samples in {unit}, a compound unit with a logarithmic \
             part, as no statistic or sensitivity does"
        )));
    }
    if quantity::kind(unit)? == "absolute" {
        let (instead, of) = if statistic == GEOMETRIC_MEAN {
            ("mean(...)", "their mean")
        } else {
            ("sigma(...)", "their spread")
        };
        let difference = quantity::difference_unit(unit)?;
        return Err(Refused::Rule(format!(
            "{statistic}(...) takes no temperature in {unit}, as a ratio of temperatures in \
             {unit} depends on where their zero is: {of} is {instead}, in {}",
            if statistic == GEOMETRIC_MEAN {
                unit
            } else {
                &difference
            }
        )));
    }
    Ok(())
}

/// The label of the member of an expectation of several values, `each`,
/// whose key is `key`, of its label `label`, which holds `{}` once: the key
/// in its place, `held_b` of `held_{}`, as the core records the member and
/// the checker names it in a refusal of it.
pub fn keyed_label(label: &str, key: &str) -> String {
    label.replacen("{}", key, 1)
}

/// Why a spread of Monte Carlo samples (`Statistic.spread`) is refused
/// `what`, its negation or a negative number or quantity that scales,
/// multiplies or divides it, as `"a negative quantity, -0.001 A,"`: a
/// spread is never negative, as one that was would pass any upper limit
/// however large it is, at a limit, a range's upper bound, a member of
/// `worst(...)` and a shift alike (decisions/specs.md, "An expression of a
/// Monte Carlo statistic is the estimate's arithmetic, ..."). The words
/// name `abs(...)`, which takes the size of what has a sign; the checker,
/// the runner and the core refuse alike.
pub fn never_negated(what: &str) -> String {
    format!(
        "a spread is never negated: {what} would make it negative, which passes any upper limit \
         however large the spread is; take the size of what has a sign, abs(...)"
    )
}

/// Refuses a reduction of several values, `word`, of values in `unit`:
/// `sum` and `peak_to_peak` compute a sum and a difference, which a value
/// in dB, a level and a compound unit with a logarithmic part take none of;
/// `greatest` and `least`, which only order, take each. Each refusal says
/// what composes them instead; the checker and the runner refuse alike.
pub fn reduction_unit(word: &str, unit: &str) -> Result<(), Refused> {
    if !matches!(word, "sum" | "peak_to_peak") {
        return Ok(());
    }
    let Some(kind) = logarithmic(unit)? else {
        return Ok(());
    };
    let why = match (word, kind) {
        (_, Logarithmic::Compound) => format!(
            "{word}(...) takes no values in {unit}, a compound unit with a logarithmic part, \
             which takes no arithmetic: greatest(...) and least(...), which only order, take them"
        ),
        ("peak_to_peak", Logarithmic::Decibels) => format!(
            "peak_to_peak(...) is the greatest less the least, and values in {unit} compose by \
             ratio: greatest_to_least_ratio(...) is the greatest over the least, in {unit}"
        ),
        ("peak_to_peak", Logarithmic::Level(_)) => format!(
            "peak_to_peak(...) is the greatest less the least, and levels, as in {unit}, compose \
             by ratio: greatest_to_least_ratio(...) is the greatest over the least, a gain in dB"
        ),
        (_, Logarithmic::Decibels) => format!(
            "sum(...) adds, and values in {unit} compose by ratio: write their product, a * b, \
             which adds their {unit}"
        ),
        (_, Logarithmic::Level(linear)) => format!(
            "sum(...) adds, and levels, as in {unit}, have no sum: their values add in {linear}, \
             sum(to(x, \"{linear}\"))"
        ),
    };
    Err(Refused::Rule(why))
}

#[cfg(test)]
#[path = "bounds_tests.rs"]
mod tests;
