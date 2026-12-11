// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Recording a measurement (proposals/done/measurements.md, step 3): an
//! expectation of values (`values`), each quantity checked whole when it is
//! stated, and every value against what its limit holds beside the use's
//! requirement (`holds`); its limit made of quantities, into whose unit
//! its values are converted (`Made`); and the measurement that it records,
//! of the value nearest failing, all but its test and condition, which the
//! recording gives (decisions/specs.md, "A measurement's figures reach
//! the core as quantities, ..."). As spec.py's `Expectation` and
//! `_recorded` did, in their order and their words: of a statement's faults
//! that the crate checks, the first that spec.py checked gives its error.
//! What isn't a quantity, its caller refuses before (spec.py, naming its
//! Python type; the runner of data, its type checker).

use std::collections::HashSet;
use std::fmt;

use buffa::{EnumValue, Enumeration, MessageField};
use expectations_rust_proto::ledare::Statistic;
use holds_rust_proto::ledare::Holds;
use measurement_rust_proto::ledare::__buffa::oneof::limit::Kind;
use measurement_rust_proto::ledare::{Every, EveryMember, Limit, Measurement, Sampled};
use quantity_rust_proto::ledare::Quantity;

use crate::Error;
use crate::estimates;
use crate::limits::{self, Figure};
use crate::values::{Given, Held, Value, whole};

/// ngspice's absolute tolerance of a node's voltage, `vntol`, in volts: its
/// default, ledare/sim/tolerances.py's `VNTOL`, to which
/// expectations_extension_test holds it.
const VNTOL: f64 = 1e-6;

/// How far below zero a drop that holds a supply's wiring may come out and
/// still be a drop of zero: ngspice converges each node's voltage to its
/// vntol, so a difference of two, as a drop is, to twice that.
const DROP_NOISE: f64 = 2.0 * VNTOL;

/// Bounds that lie closer together than this fraction of their size or the
/// limit's are the rounding of samples that don't vary, about 1e-16 of
/// them: the blocks' checks' bounds stand 0.66 % of their limits from their
/// estimates at the least.
const UNSPREAD: f64 = 1e-12;

/// Why an expectation can't be stated, as spec.py raised it: of a quantity,
/// one without its value or its unit, a unit that the registry doesn't read
/// or a value that doesn't convert, which Python raises as its
/// `QuantityError`; else a `ValueError`'s words.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    Quantity(String),
    Value(Error),
}

impl Refusal {
    /// The crate `quantity`'s error as it is.
    fn unit(error: quantity::Error) -> Refusal {
        Refusal::Quantity(error.to_string())
    }

    /// The crate `quantity`'s error of what `named` names.
    fn of(named: &str, error: quantity::Error) -> Refusal {
        Refusal::Quantity(format!("{named}: {error}"))
    }
}

impl From<Error> for Refusal {
    fn from(error: Error) -> Refusal {
        Refusal::Value(error)
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Quantity(words) => f.write_str(words),
            Refusal::Value(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Refusal {}

pub use bounds::{Band, converts_within_kind};
use bounds::{Refused, Target};

impl From<Refused> for Refusal {
    fn from(refused: Refused) -> Refusal {
        match refused {
            Refused::Unit(error) => Refusal::unit(error),
            Refused::Rule(words) => Refusal::Value(Error(words)),
        }
    }
}

/// Checks that a range's upper bound, in `high_unit`, converts into its
/// lower bound's unit, `low_unit`, within its kind, as the range is made in
/// it (`bounds::between_units`).
pub fn check_between_units(label: &str, low_unit: &str, high_unit: &str) -> Result<(), Refusal> {
    Ok(bounds::between_units(label, low_unit, high_unit)?)
}

/// Checks that `band` is one that a target in `target_unit` takes, and,
/// where it is known, that its tolerance's unit, `tolerance_unit`, is one
/// that the band takes about it (`bounds::band_units`).
pub fn check_band_units(
    label: &str,
    band: Band,
    target_unit: &str,
    tolerance_unit: Option<&str>,
) -> Result<(), Refusal> {
    Ok(bounds::band_units(
        label,
        band,
        target_unit,
        tolerance_unit,
    )?)
}

/// A figure as a refusal of its domain names it, "-0.1 V", or of no unit,
/// "-0.1".
fn shown(value: f64, unit: &str) -> String {
    let figure = ledare_literals::float(value);
    if unit.is_empty() || unit == "1" {
        figure
    } else {
        format!("{figure} {unit}")
    }
}

/// The limit of a band about `target` of `band`'s kind and `tolerance`, of
/// the expectation `label`, and its unit, the target's, in which the band
/// is made (decisions/specs.md, "A band about a target states its kind,
/// ..."): its units as `check_band_units` takes them, the tolerance then
/// converted into the unit that the band reads it in; and its domain held
/// before the band is formed, an absolute tolerance and a fraction finite
/// and not negative, a linear factor finite and at least 1 and one in dB
/// finite and at least 0 dB, about a target that is finite, and positive
/// where it is linear; and an edge that comes out infinite refused
/// (`limits`).
pub fn band_limit(
    label: &str,
    target: &Quantity,
    band: Band,
    tolerance: &Quantity,
) -> Result<(Limit, String), Refusal> {
    let stated = |quantity: &Quantity| {
        whole(quantity).map_err(|e| Refusal::Quantity(format!("{label}: its limit is {e}")))
    };
    let (about, unit) = stated(target)?;
    let (by, by_unit) = stated(tolerance)?;
    check_band_units(label, band, &unit, Some(&by_unit))?;
    let refused = |words: String| -> Result<(Limit, String), Refusal> { Err(Error(words).into()) };
    let limit = match (band, bounds::target(&unit).map_err(Refusal::unit)?) {
        (Band::Absolute | Band::Relative, _) => {
            if !(by.is_finite() && by >= 0.0) {
                let tolerance = if band == Band::Absolute {
                    "an absolute tolerance"
                } else {
                    "a relative tolerance"
                };
                return refused(format!(
                    "{label}: {tolerance} is finite and not negative, not {}",
                    shown(by, &by_unit)
                ));
            }
            if band == Band::Absolute {
                let difference = quantity::difference_unit(&unit).map_err(Refusal::unit)?;
                let by = quantity::convert(by, &by_unit, &difference).map_err(Refusal::unit)?;
                limits::absolute(about, by)?
            } else {
                let fraction = quantity::convert(by, &by_unit, "1").map_err(Refusal::unit)?;
                limits::relative(about, fraction)?
            }
        }
        (Band::Factor, Target::Logarithmic) => {
            if !(by.is_finite() && by >= 0.0) {
                return refused(format!(
                    "{label}: a factor in dB is finite and at least 0 dB, not {}",
                    shown(by, &by_unit)
                ));
            }
            if !about.is_finite() {
                return refused(format!(
                    "{label}: a factor's target is finite, not {}",
                    shown(about, &unit)
                ));
            }
            limits::absolute(about, by)?
        }
        (Band::Factor, _) => {
            let factor = quantity::convert(by, &by_unit, "1").map_err(Refusal::unit)?;
            if !(factor.is_finite() && factor >= 1.0) {
                return refused(format!(
                    "{label}: a factor is finite and at least 1, not {}",
                    shown(by, &by_unit)
                ));
            }
            if !(about.is_finite() && about > 0.0) {
                return refused(format!(
                    "{label}: a factor's target is finite and positive, not {}",
                    shown(about, &unit)
                ));
            }
            limits::factor(about, factor)?
        }
    };
    Ok((limit, unit))
}

/// The limit of the range from `low` to `high`, of the expectation `label`,
/// and its unit, the lower bound's, into which the upper bound converts
/// within its kind (`check_between_units`).
pub fn range_limit(
    label: &str,
    low: &Quantity,
    high: &Quantity,
) -> Result<(Limit, String), Refusal> {
    let stated = |quantity: &Quantity| {
        whole(quantity).map_err(|e| Refusal::Quantity(format!("{label}: its limit is {e}")))
    };
    let (bottom, unit) = stated(low)?;
    let (top, top_unit) = stated(high)?;
    check_between_units(label, &unit, &top_unit)?;
    let top = quantity::convert(top, &top_unit, &unit).map_err(Refusal::unit)?;
    Ok((limits::between(bottom, top)?, unit))
}

/// An expectation labelled `label` of its values, each by its key, of
/// several (`worst`) or of one, named by nothing, waiting for its limit,
/// which holds `holds` beside the use's requirement.
#[derive(Clone, PartialEq, Debug)]
pub struct Expectation {
    label: String,
    every: bool,
    values: Vec<(String, Value)>,
    holds: EnumValue<Holds>,
}

impl Expectation {
    /// The expectation of `values`: each quantity checked whole, its value
    /// and its unit, which the registry reads, an error of one that isn't
    /// naming it, and each statistic refused in dB, a level or a compound
    /// unit with a logarithmic part, which no arithmetic statistic is
    /// (`bounds::statistic_unit`), so that one made by hand reads as no
    /// level where it is a difference, but a geometric one, of samples'
    /// logarithms, in dB or a level (`Statistic.geometric`), which no
    /// compound unit is either; each whose estimate or a bound isn't finite,
    /// in its own unit, before any is converted into its limit's or ranked
    /// among several (`estimates::not_finite`), so that a NaN never passes,
    /// and a finite statistic in `W` held to a limit in `dBm` is still held,
    /// though its bound of 0 W is -inf dBm; and a geometric spread held to a
    /// factor's domain (`factor_domain`); then each value checked against
    /// what `holds` says that it holds (`holding`).
    pub fn new(
        label: &str,
        every: bool,
        values: Vec<(String, Given)>,
        holds: EnumValue<Holds>,
    ) -> Result<Expectation, Refusal> {
        let mut expectation = Expectation {
            label: label.to_string(),
            every,
            values: Vec::with_capacity(values.len()),
            holds,
        };
        for (key, given) in values {
            let value = Value::of(given).map_err(|e| Refusal::of(&expectation.named(&key), e))?;
            if let Value::Statistic(statistic) = &value
                && !statistic.unit.is_empty()
                && match quantity::kind(&statistic.unit).map_err(Refusal::unit)? {
                    "level" => {
                        !statistic.geometric
                            || bounds::logarithmic_compound(&statistic.unit)
                                .map_err(Refusal::unit)?
                    }
                    "slope" => true,
                    _ => false,
                }
            {
                return Err(Refusal::Value(Error(format!(
                    "{}: a statistic in {}, which composes by ratio or takes no arithmetic, is no \
                     statistic's: no statistic is in dB, a level or a compound unit with a \
                     logarithmic part; take it of the samples' values in their linear unit",
                    expectation.named(&key),
                    statistic.unit
                ))));
            }
            if let Value::Statistic(statistic) = &value
                && ![statistic.estimate, statistic.lower, statistic.upper]
                    .iter()
                    .all(|figure| figure.is_finite())
            {
                return Err(Refusal::Value(Error(estimates::not_finite(
                    &format!("{}: its statistic", expectation.named(&key)),
                    statistic.estimate,
                    &statistic.unit,
                    statistic.lower,
                    statistic.upper,
                ))));
            }
            if let Value::Statistic(statistic) = &value {
                factor_domain(&expectation.named(&key), statistic)?;
            }
            expectation.values.push((key, value));
        }
        for (key, value) in &expectation.values {
            expectation.check_holding(key, value)?;
        }
        Ok(expectation)
    }

    fn named(&self, key: &str) -> String {
        named(&self.label, self.every, key)
    }

    /// Checks `value` against what the limit holds: one that holds a
    /// supply's wiring read in V where it is of a voltage's dimension, as
    /// it is, in its own unit, else.
    fn check_holding(&self, key: &str, value: &Value) -> Result<(), Refusal> {
        let wiring = self.holds == Holds::SUPPLY_WIRING
            && quantity::same_dimension(value.unit(), "V").map_err(Refusal::unit)?;
        let (held, unit) = if wiring {
            (value.converted("V", None).map_err(Refusal::unit)?, "V")
        } else {
            (value.held(), value.unit())
        };
        Ok(holding(&held, &self.named(key), unit, self.holds)?)
    }

    /// `limit`, a bound of a limit, which is a quantity: its value and its
    /// unit, where it is whole.
    fn stated(&self, limit: &Quantity) -> Result<(f64, String), Refusal> {
        whole(limit).map_err(|e| Refusal::Quantity(format!("{}: its limit is {e}", self.label)))
    }

    /// At least `limit`.
    pub fn at_least(&self, limit: &Quantity) -> Result<Made, Refusal> {
        let (bound, unit) = self.stated(limit)?;
        self.made(limits::at_least(bound), unit)
    }

    /// At most `limit`.
    pub fn at_most(&self, limit: &Quantity) -> Result<Made, Refusal> {
        let (bound, unit) = self.stated(limit)?;
        self.made(limits::at_most(bound), unit)
    }

    /// From `low` to `high`, in `low`'s unit, into which `high` converts
    /// within its kind (`range_limit`).
    pub fn between(&self, low: &Quantity, high: &Quantity) -> Result<Made, Refusal> {
        let (limit, unit) = range_limit(&self.label, low, high)?;
        self.made(limit, unit)
    }

    /// Within a band about `target` of `band`'s kind and `tolerance`, in the
    /// target's unit (`band_limit`): refused of a value in a compound unit
    /// with a logarithmic part (`bounds::band_value_unit`).
    pub fn within(
        &self,
        target: &Quantity,
        band: Band,
        tolerance: &Quantity,
    ) -> Result<Made, Refusal> {
        for (key, value) in &self.values {
            bounds::band_value_unit(&self.named(key), value.unit())?;
        }
        let (limit, unit) = band_limit(&self.label, target, band, tolerance)?;
        self.made(limit, unit)
    }

    /// `limit`, in `unit`, and the values converted into it, where they are
    /// compared and recorded: refused for a value of another dimension, as a
    /// value in dB is of a linear unit's (`bounds::decibels_apart`). Of a
    /// limit in a level that holds an arithmetic statistic, the values are
    /// judged in the level's linear unit, and shown in the level (`Judged`).
    fn made(&self, limit: Limit, unit: String) -> Result<Made, Refusal> {
        let judged = self.judged(&limit, &unit)?;
        let mut values = Vec::with_capacity(self.values.len());
        let mut own = Vec::with_capacity(self.values.len());
        for (key, value) in &self.values {
            let named = self.named(key);
            if !quantity::same_dimension(value.unit(), &unit).map_err(Refusal::unit)? {
                let hint = bounds::decibels_apart(value.unit(), &unit)
                    .map_or(String::new(), |why| format!(": {why}"));
                return Err(Refusal::Quantity(format!(
                    "{named}: a value in {} is held to a limit in {unit}, of another \
                     dimension{hint}",
                    value.unit()
                )));
            }
            let held = if judged.is_some() {
                value.shown(&unit)
            } else {
                value.converted(&unit, Some(&limit))
            }
            .map_err(|e| Refusal::of(&named, e))?;
            values.push((key.clone(), held));
            own.push(match value {
                Value::Statistic(statistic) => Some(statistic.clone()),
                Value::Quantity { .. } => None,
            });
        }
        // A relative margin is recorded where 0 in the limit's unit is no
        // quantity, which isn't so of a level or degC, nor of a factor, a
        // geometric sigma, as a factor of 1 is no spread (decisions/specs.md,
        // "A margin is the signed distance from the value to the bound that
        // applies, ...").
        let factor = self.values.iter().any(|(_, value)| {
            matches!(value, Value::Statistic(statistic) if statistic.geometric && statistic.spread)
        });
        let relative = quantity::has_true_zero(&unit).map_err(Refusal::unit)? && !factor;
        Ok(Made {
            label: self.label.clone(),
            every: self.every,
            holds: self.holds,
            limit,
            unit,
            values,
            own,
            judged,
            quantities: true,
            relative,
        })
    }

    /// Of `limit`, in `unit`, where `unit` is a level against a reference,
    /// as `dBm`, and it holds an arithmetic statistic of a linear unit: the
    /// limit and every value's figure in the level's linear unit, `W`, in
    /// which a statistic's bounds are judged and `worst(...)`'s member
    /// chosen, so that the limit's spelling, `1 mW` or `0 dBm`, changes
    /// neither, a bound below zero failing `at_least` rather than having no
    /// level; none of any other limit, a quantity's alone, or a geometric
    /// statistic's, which is of its figures in the level (decisions/specs.md,
    /// "A statistic is of quantities, ...").
    fn judged(&self, limit: &Limit, unit: &str) -> Result<Option<Judged>, Refusal> {
        if quantity::kind(unit).map_err(Refusal::unit)? != "level"
            || bounds::logarithmic_compound(unit).map_err(Refusal::unit)?
        {
            return Ok(None);
        }
        let Ok(linear) = quantity::normative(unit) else {
            return Ok(None);
        };
        let statistic = self.values.iter().any(|(_, value)| {
            matches!(value, Value::Statistic(statistic)
                if !statistic.geometric && quantity::kind(&statistic.unit) == Ok("linear"))
        });
        if !statistic {
            return Ok(None);
        }
        let mut figures = Vec::with_capacity(self.values.len());
        for (key, value) in &self.values {
            let held = value
                .converted(&linear, None)
                .map_err(|e| Refusal::of(&self.named(key), e))?;
            figures.push(held.figure());
        }
        let limit = limits::mapped(limit, |bound| quantity::convert(bound, unit, &linear))
            .map_err(Refusal::unit)?;
        Ok(Some(Judged { limit, figures }))
    }
}

/// Of a limit in a level that holds an arithmetic statistic of a linear
/// unit, the limit and its values' figures in the level's linear unit, in
/// which a statistic's bounds are judged and `worst(...)`'s member chosen
/// (`Expectation::judged`); the measurement shows them in the level.
#[derive(Clone, PartialEq, Debug)]
struct Judged {
    limit: Limit,
    figures: Vec<Figure>,
}

impl Judged {
    /// What `shown`, a value's figure in the level, shows of the figure that
    /// the limit judges of it in the linear unit, `judged`: the value, or the
    /// bound on the side that the judgement checks.
    fn shown(&self, shown: Figure, judged: Figure) -> f64 {
        match (shown, judged) {
            (
                Figure::Bounds { lower, upper },
                Figure::Bounds {
                    lower: below,
                    upper: above,
                },
            ) => {
                if limits::checks_lower(below, above, &self.limit) {
                    lower
                } else {
                    upper
                }
            }
            (shown, _) => shown.checked(&self.limit),
        }
    }
}

/// An expectation with its limit, its values in the limit's unit, waiting
/// to be recorded: all of a statement's limits are made, and their values
/// converted, before any is recorded (as spec.py's `Expectations` did).
#[derive(Clone, PartialEq, Debug)]
pub struct Made {
    label: String,
    every: bool,
    holds: EnumValue<Holds>,
    limit: Limit,
    unit: String,
    values: Vec<(String, Held)>,
    // Each value's statistic in its own unit, before it was converted into
    // the limit's, whose samples' spread `spread` checks; None of a number.
    own: Vec<Option<Statistic>>,
    // Where the limit is in a level and holds an arithmetic statistic, the
    // figures in its linear unit that it judges, which `values` shows.
    judged: Option<Judged>,
    // Whether its values were quantities, which a table writes with the
    // prefix that the library chooses (`Measurement.quantity`).
    quantities: bool,
    // Whether it records a relative margin, or marks that it records none.
    relative: bool,
}

impl Made {
    /// A functional check labelled `label` of `values`, each 1 (true) or 0
    /// (false), of several (`worst`) or of one: numbers of no unit, held
    /// to at least 1, the one expectation that isn't of quantities, which
    /// records a relative margin always.
    pub fn functional(label: &str, every: bool, values: Vec<(String, f64)>) -> Made {
        Made {
            label: label.to_string(),
            every,
            holds: EnumValue::from(Holds::HOLDS_UNSPECIFIED),
            limit: limits::at_least(1.0),
            unit: String::new(),
            own: vec![None; values.len()],
            judged: None,
            values: values
                .into_iter()
                .map(|(key, value)| (key, Held::Number(value)))
                .collect(),
            quantities: false,
            relative: true,
        }
    }

    /// The measurement that it records, but its test and condition: of the
    /// value nearest failing its limit, which a statistic is by its bound
    /// towards it (`limits::measure`), with its margins, and of several
    /// values (`worst`) which one it is, how many there are, and every
    /// member's key and value (and point estimate for statistics) in the
    /// keys' order. Of a limit in a level that holds an arithmetic
    /// statistic, the member and whether it passes are judged in the level's
    /// linear unit, and the figures shown in the level (`Judged`). Refused
    /// where the limit holds a guideline but has no upper bound, where the
    /// statistic that it records has samples that don't spread (`spread`),
    /// where `worst` names a key twice, and of no values.
    pub fn record(&self) -> Result<Measurement, Error> {
        let limit = &self.limit;
        if self.holds.to_i32() != 0 && matches!(limit.kind, Some(Kind::AtLeast(_))) {
            return Err(Error(format!(
                "{}: a limit that holds {} bounds it from above (`at_most`, `between`, \
                 `within`), as a budget does",
                self.label,
                holds_name(self.holds)?
            )));
        }
        let figures: Vec<_> = self.values.iter().map(|(_, held)| held.figure()).collect();
        let one = normative_one(&self.unit);
        let none = || Error("no figures to measure".to_string());
        // Each member's figure as the measurement shows it: of a judgement
        // in the linear unit, the bound on the side that it checks, in the
        // level.
        let checked = |index: usize| match &self.judged {
            Some(judged) => judged.shown(figures[index], judged.figures[index]),
            None => figures[index].checked(limit),
        };
        let (found, passed) = match &self.judged {
            Some(judged) => {
                let judged_found =
                    limits::measure_in(&judged.figures, &judged.limit, 1.0).ok_or_else(none)?;
                let value = checked(judged_found.index);
                let found = limits::Measured {
                    index: judged_found.index,
                    value,
                    margins: limits::margins_in(value, limit, one),
                };
                (found, judged_found.margins.passed())
            }
            None => {
                let found = limits::measure_in(&figures, limit, one).ok_or_else(none)?;
                (found, found.margins.passed())
            }
        };
        let (key, chosen) = &self.values[found.index];
        let mut sampled = MessageField::none();
        if let Held::Statistic(statistic) = chosen {
            let own = self.own.get(found.index).cloned().flatten();
            spread(
                statistic,
                own.as_ref(),
                limit,
                &self.unit,
                &named(&self.label, self.every, key),
            )?;
            sampled = MessageField::some(Sampled {
                estimate: statistic.estimate,
                samples: statistic.samples,
                confidence: statistic.confidence,
                geometric: statistic.geometric,
                ..Default::default()
            });
        }
        let every = if self.every {
            let mut seen = HashSet::with_capacity(self.values.len());
            let mut members = Vec::with_capacity(self.values.len());
            for (member_key, held) in &self.values {
                if !seen.insert(member_key.as_str()) {
                    return Err(Error(format!(
                        "{}: duplicate key {member_key:?} in `worst`",
                        self.label
                    )));
                }
                let estimate = match held {
                    Held::Number(_) => None,
                    Held::Statistic(statistic) => Some(statistic.estimate),
                };
                members.push(EveryMember {
                    key: member_key.clone(),
                    value: checked(members.len()),
                    estimate,
                    ..Default::default()
                });
            }
            debug_assert_eq!(members[found.index].key, *key);
            debug_assert_eq!(members[found.index].value.to_bits(), found.value.to_bits());
            debug_assert_eq!(
                members[found.index].estimate.map(f64::to_bits),
                sampled.as_option().map(|s| s.estimate.to_bits())
            );
            MessageField::some(Every {
                key: key.clone(),
                count: i32::try_from(self.values.len()).unwrap_or(i32::MAX),
                members,
                ..Default::default()
            })
        } else {
            MessageField::none()
        };
        let margins = found.margins;
        let mut measurement = Measurement {
            label: self.label.clone(),
            value: found.value,
            unit: self.unit.clone(),
            limit: MessageField::some(limit.clone()),
            passed,
            margin: margins.margin,
            sampled,
            holds: self.holds,
            every,
            quantity: self.quantities,
            ..Default::default()
        };
        // A measurement that records no relative margin says so, as one
        // that is unset is +0, which proto3 doesn't write.
        if self.relative {
            measurement.relative_margin = margins.relative;
        } else {
            measurement.no_relative_margin = true;
        }
        Ok(measurement)
    }
}

/// Refuses `statistic`, of the expectation `named`, where it is a geometric
/// spread, a factor, that isn't one: in a unit of no number's dimension and
/// no ratio's level, or with a figure under 1 or under 0 dB, as one made by
/// hand may be, which would pass any limit that a factor of at least 1
/// passes. One whose figure isn't finite is refused before it
/// (`Expectation::new`).
fn factor_domain(named: &str, statistic: &Statistic) -> Result<(), Refusal> {
    if !(statistic.geometric && statistic.spread) {
        return Ok(());
    }
    let unit = &statistic.unit;
    let decibels = quantity::unspecified_ratio_level(unit).map_err(Refusal::unit)?
        && !bounds::logarithmic_compound(unit).map_err(Refusal::unit)?;
    let number = quantity::kind(unit).map_err(Refusal::unit)? == "linear"
        && quantity::convert(1.0, unit, "1").is_ok();
    if !(decibels || number) {
        return Err(Refusal::Value(Error(format!(
            "{named}: a geometric spread is a factor, a number of at least 1 or a value in dB of at \
             least 0 dB, not a statistic in {unit}"
        ))));
    }
    let (floor, of) = if decibels { (0.0, "0 dB") } else { (1.0, "1") };
    for figure in [statistic.lower, statistic.estimate, statistic.upper] {
        let figure = if decibels {
            figure
        } else {
            quantity::convert(figure, unit, "1").map_err(Refusal::unit)?
        };
        if figure < floor {
            return Err(Refusal::Value(Error(format!(
                "{named}: a geometric spread is a factor of at least {of}, and this one's figures \
                 are {}, {} and {} {unit}",
                ledare_literals::float(statistic.lower),
                ledare_literals::float(statistic.estimate),
                ledare_literals::float(statistic.upper)
            ))));
        }
    }
    Ok(())
}

/// One of `unit`'s dimension's normative unit, in `unit`, 1000 of `mV`, by
/// which a limit of no size is relative (`limits::margins_in`); 1 of a unit
/// that has no normative unit, as `dB`, and of no unit, whose relative
/// margins are the figures' own.
pub fn normative_one(unit: &str) -> f64 {
    if unit.is_empty() {
        return 1.0;
    }
    quantity::normative(unit)
        .and_then(|normative| quantity::convert(1.0, &normative, unit))
        .ok()
        .filter(|one| one.is_finite() && *one > 0.0)
        .unwrap_or(1.0)
}

/// `label`, and of several values (`worst`) the key of the one meant:
/// "dnl_3sigma[0]".
fn named(label: &str, every: bool, key: &str) -> String {
    if every {
        format!("{label}[{key}]")
    } else {
        label.to_string()
    }
}

/// The name of `holds`, as protobuf's Python names an enum's value, and
/// its words for one that the enum doesn't define.
fn holds_name(holds: EnumValue<Holds>) -> Result<&'static str, Error> {
    match holds {
        EnumValue::Known(known) => Ok(known.proto_name()),
        EnumValue::Unknown(number) => Err(Error(format!(
            "Enum Holds has no name defined for value {number}"
        ))),
    }
}

/// Refuses `value`, in `unit`, of the expectation `named`, where it can't
/// hold what `holds` says that it holds: a guideline on resistors' size is
/// held by a spread's bound alone (`Statistic.spread`), not by a mean, a
/// shifted statistic or a plain value, and one on a supply's wiring by a
/// value in V, a sanity check of its unit only; neither by a geometric
/// spread, a factor, until sign-off reads one; and the latter by a drop
/// that isn't negative, which its limit's upper bound bounds: a drop stated
/// from the load's side would pass any such limit, however large. A spread
/// is never negative, as its arithmetic refuses whatever would negate it
/// (`estimates`). A drop below zero by no more than the simulator's noise
/// (`DROP_NOISE`) is a drop of zero. The table trusts what a report
/// records.
fn holding(value: &Held, named: &str, unit: &str, holds: EnumValue<Holds>) -> Result<(), Error> {
    let statistic = match value {
        Held::Statistic(statistic) => Some(statistic),
        Held::Number(_) => None,
    };
    if holds.to_i32() != 0 && statistic.is_some_and(|s| s.geometric && s.spread) {
        return Err(Error(format!(
            "{named}: a geometric spread, geometric_sigma(...), holds no guideline \
             (holds={}), as sign-off reads a guideline of a standard deviation's bound, \
             sigma(...)",
            holds_name(holds)?
        )));
    }
    if holds == Holds::RESISTOR_SIZE && !statistic.is_some_and(|s| s.spread) {
        return Err(Error(format!(
            "{named}: only a spread of Monte Carlo samples, a standard deviation's bound \
             (`sigma`, scaled or its absolute value), may hold resistors' size \
             (holds=RESISTOR_SIZE), not a mean, a shifted statistic or a plain value, as it \
             says that the limit bounds the spread that the resistors' mismatch gives \
             (decisions/signoff.md, \"A guideline of the PDK's that only a limit of the \
             block's spec can hold ...\")"
        )));
    }
    if holds == Holds::SUPPLY_WIRING && unit != "V" {
        let unit = if unit.is_empty() { "no unit" } else { unit };
        return Err(Error(format!(
            "{named}: only a drop of a supply or ground, in V, may hold a supply's wiring \
             (holds=SUPPLY_WIRING), not a value in {unit}"
        )));
    }
    let drop = match value {
        Held::Statistic(statistic) => statistic.estimate,
        Held::Number(value) => *value,
    };
    if holds == Holds::SUPPLY_WIRING && drop < -DROP_NOISE {
        return Err(Error(format!(
            "{named}: a drop that holds a supply's wiring (holds=SUPPLY_WIRING) isn't negative, \
             as its limit's upper bound bounds it, and this is {} V, below zero by more than \
             the simulator's noise, {} V: state it from the supply's side, its port above the \
             load's",
            python_format::format_g(drop),
            python_format::format_g(DROP_NOISE)
        )));
    }
    Ok(())
}

/// Refuses `statistic`, which the expectation `named` records against
/// `limit`, in `unit`, where its samples don't spread: they measure no
/// mismatch, and a check of them would pass measuring nothing
/// (decisions/specs.md, "A statistic of samples that don't spread is
/// refused"), as its bounds lie within `UNSPREAD` of the largest of their
/// sizes and the limit's. The samples spread or don't in their own unit,
/// `own`, the statistic before it was converted into the limit's, against
/// the limit's ends in it: so that a statistic of powers held to a limit in
/// dBm, whose bounds of 0 W would be -inf there, is held as one held to a
/// limit in W, and `statistic` itself where the ends don't convert. A
/// statistic that isn't finite in its own unit is refused before it
/// (`Expectation::new`), so that a sample that isn't a number never reads as
/// samples that don't spread; a bound that only its conversion makes
/// infinite, as 0 W in dBm, or a limit that isn't finite, is checked as any
/// other. A geometric statistic's samples spread or
/// don't as the core decided of their logarithms when it computed it, before
/// any conversion or power (`Statistic.unspread`, statistics.rs), which
/// nothing here derives again.
fn spread(
    statistic: &Statistic,
    own: Option<&Statistic>,
    limit: &Limit,
    unit: &str,
    named: &str,
) -> Result<(), Error> {
    let geometric = own.unwrap_or(statistic);
    if geometric.geometric {
        return if geometric.unspread {
            Err(unspread(named, geometric.samples))
        } else {
            Ok(())
        };
    }
    let ends = match &limit.kind {
        Some(Kind::Between(range)) => vec![range.low, range.high],
        Some(Kind::AtLeast(bound) | Kind::AtMost(bound)) => vec![*bound],
        None => vec![],
    };
    let own_ends = own.and_then(|own| {
        ends.iter()
            .map(|end| quantity::convert(*end, unit, &own.unit).ok())
            .collect::<Option<Vec<f64>>>()
            .map(|converted| (own, converted))
    });
    let (statistic, ends) = own_ends.unwrap_or((statistic, ends));
    let mut figures = vec![statistic.lower, statistic.upper];
    figures.extend(ends);
    if !figures.iter().all(|figure| figure.is_finite()) {
        return Ok(());
    }
    let size = figures
        .iter()
        .map(|figure| figure.abs())
        .fold(0.0, f64::max);
    if statistic.upper - statistic.lower > UNSPREAD * size {
        return Ok(());
    }
    Err(unspread(named, statistic.samples))
}

/// Why the statistic of the expectation `named`, of `samples` samples, is
/// refused: they don't spread.
fn unspread(named: &str, samples: i32) -> Error {
    Error(format!(
        "{named}: its {samples} samples don't spread, so they measure no mismatch, and a check of \
         them would pass measuring nothing: the models vary none of the devices that it depends \
         on, or how it is computed fixes it, as a line through two codes does their errors. Give \
         those devices a mismatch, or leave the statistic out (decisions/specs.md, \"A \
         statistic of samples that don't spread is refused\")"
    ))
}

#[cfg(test)]
#[path = "recording_tests.rs"]
mod tests;
