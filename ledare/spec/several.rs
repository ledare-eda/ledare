// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Several values in one statement (proposals/done/measurements.md, step 3):
//! every one of them held to one limit (`every`), or each held to its
//! limit as a measurement of its own (`each`), and a functional check's
//! conditions, as spec.py's `every`, `each`, `Expectations` and
//! `expect_true` stated them, in their order and their words
//! (decisions/specs.md, "A test holds several values to one limit by
//! stating it of every one of them ..." and "Values that the report names
//! apart are expectations of `each`, ..."): the values by their keys, or by
//! their positions counted from a start; a label that names each value by
//! its key in `{}`, and the refusal of two keys that name one measurement;
//! a limit by key; and every key's limit made, and its values converted
//! into its unit, before any is recorded.
//!
//! A key is a name, a string, as the caller names a mapping's keys (spec.py,
//! by `str`), so that a limit's mapping is matched to the values by its
//! keys' names. The caller reads a mapping, or other values in their order,
//! and says which values are conditions; a value or a bound of a type that
//! no statement takes, it refuses in its own words, which name its type,
//! and this raises them where spec.py raised them among the statement's
//! other refusals (`Offered::Refused`, `Bound::Refused`), so that of a
//! statement with two faults, the one that spec.py named is named.

use std::any::Any;
use std::collections::HashSet;
use std::fmt;

use buffa::EnumValue;
use holds_rust_proto::ledare::Holds;
use quantity_rust_proto::ledare::Quantity;

use crate::Error;
use crate::recording::{Expectation, Made, Refusal};
use crate::values::Given;

/// Why a statement of several values, or what it holds, can't be stated,
/// as spec.py raised it: a value or a bound of a type that it doesn't
/// take, in a TypeError's words; a refusal of a value or of its limit
/// (`Refusal`), a QuantityError's or a ValueError's; or an error of the
/// caller's own, as of a fraction that isn't a number, which it raises as
/// it is (`Expectations::within_relative`).
pub enum Fault {
    Type(String),
    Refused(Refusal),
    Raised(Box<dyn Any>),
}

impl fmt::Debug for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Type(words) => write!(f, "TypeError: {words}"),
            Fault::Refused(refusal) => write!(f, "{refusal:?}"),
            Fault::Raised(_) => f.write_str("an error of the caller's own"),
        }
    }
}

impl From<Refusal> for Fault {
    fn from(refusal: Refusal) -> Fault {
        Fault::Refused(refusal)
    }
}

impl From<Error> for Fault {
    fn from(error: Error) -> Fault {
        Fault::Refused(Refusal::Value(error))
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Type(words) => f.write_str(words),
            Fault::Refused(refusal) => refusal.fmt(f),
            Fault::Raised(_) => f.write_str("an error of the caller's own"),
        }
    }
}

impl std::error::Error for Fault {}

/// A value as its caller gives it: a value that a limit holds, a quantity
/// or a statistic of them; a condition, which a functional check takes; or
/// what the caller refused, in its words after the value's name, as "the
/// value is a quantity, not a number: ...".
#[derive(Clone, PartialEq, Debug)]
pub enum Offered {
    Given(Given),
    Condition(bool),
    Refused(String),
}

impl Offered {
    /// It as a value that a limit holds, or why it can't be one, in the
    /// words of `named`, which names it.
    fn held(self, named: &str) -> Result<Given, Fault> {
        match self {
            Offered::Given(given) => Ok(given),
            Offered::Condition(_) => Err(condition_held(named)),
            Offered::Refused(words) => Err(Fault::Type(format!("{named}: {words}"))),
        }
    }
}

/// The refusal of a condition held to a limit, which `named` names.
fn condition_held(named: &str) -> Fault {
    Fault::Type(format!(
        "{named}: a condition is checked by expect_true, not held to a limit"
    ))
}

/// What an expectation holds to its limit, and a key's value of `each`:
/// one value, or several (`every`).
#[derive(Clone, PartialEq, Debug)]
pub enum Stated {
    One(Offered),
    Every(Every),
}

/// The names of `count` values: `names`, a mapping's keys as its caller
/// named them, or else the values' positions, counted from `start` as
/// Python's `enumerate` counts them. Refused, in the words of `what`,
/// `every` or `each`, for `start` beside a mapping's keys, which name its
/// values, and for no values, as a check of none would pass measuring
/// nothing.
fn keyed(
    names: Option<Vec<String>>,
    start: i64,
    count: usize,
    what: &str,
) -> Result<Vec<String>, Fault> {
    let keys = match names {
        Some(_) if start != 0 => {
            return Err(Fault::Type(format!(
                "{what}: a mapping's keys name its values, and `start` numbers the positions of \
                 other values"
            )));
        }
        Some(names) if names.len() != count => {
            return Err(Error(format!(
                "{what}: {} keys name {count} values, one each",
                names.len()
            ))
            .into());
        }
        Some(names) => names,
        // An i128 holds every i64 and the positions after it.
        None => (0..count)
            .map(|n| (i128::from(start) + n as i128).to_string())
            .collect(),
    };
    if keys.is_empty() {
        return Err(Error(format!(
            "{what}: no values, and a check of none would pass measuring nothing"
        ))
        .into());
    }
    Ok(keys)
}

/// Several values, every one of which an expectation holds to its limit,
/// each by its key (as spec.py's `every` was): conditions, which a functional
/// check takes, or values that a limit holds, all quantities or all
/// statistics of them.
#[derive(Clone, PartialEq, Debug)]
pub struct Every {
    keys: Vec<String>,
    values: Several,
}

#[derive(Clone, PartialEq, Debug)]
enum Several {
    Conditions(Vec<bool>),
    Given(Vec<Given>),
}

impl Every {
    /// Every one of `values`, named by `names`, a mapping's keys, or else
    /// by their positions counted from `start` (`keyed`): all conditions
    /// or none, each of the others a value that a limit holds, as one that
    /// the caller refused is refused by its key, and all statistics of
    /// Monte Carlo samples or none.
    pub fn new(
        names: Option<Vec<String>>,
        start: i64,
        values: Vec<Offered>,
    ) -> Result<Every, Fault> {
        let keys = keyed(names, start, values.len(), "every")?;
        if values
            .iter()
            .any(|value| matches!(value, Offered::Condition(_)))
        {
            let conditions: Option<Vec<bool>> = values
                .iter()
                .map(|value| match value {
                    Offered::Condition(condition) => Some(*condition),
                    _ => None,
                })
                .collect();
            return match conditions {
                Some(conditions) => {
                    unique_keys(&keys)?;
                    Ok(Every {
                        keys,
                        values: Several::Conditions(conditions),
                    })
                }
                None => Err(Fault::Type(
                    "every: the values are all conditions, or none is".to_string(),
                )),
            };
        }
        let given = keys
            .iter()
            .zip(values)
            .map(|(key, value)| value.held(&format!("every [{key}]")))
            .collect::<Result<Vec<_>, _>>()?;
        let statistics = given
            .iter()
            .filter(|value| matches!(value, Given::Statistic(_)))
            .count();
        if statistics != 0 && statistics != given.len() {
            return Err(Fault::Type(
                "every: the values are all statistics of Monte Carlo samples (`sigma`, \
                 `mean`), or none is"
                    .to_string(),
            ));
        }
        unique_keys(&keys)?;
        Ok(Every {
            keys,
            values: Several::Given(given),
        })
    }
}

/// Refuses duplicate keys in `every`, so every member is named by a key of
/// its own (`Every.members`). A spec's own paths give unique keys or refuse
/// duplicate names already; this refuses them of a caller of the crate too,
/// where two values under one key were held and the worse recorded before.
fn unique_keys(keys: &[String]) -> Result<(), Fault> {
    let mut seen = HashSet::with_capacity(keys.len());
    for key in keys {
        if !seen.insert(key.as_str()) {
            return Err(Error(format!("every: duplicate key {key:?}")).into());
        }
    }
    Ok(())
}

/// Values that expectations hold to their limits one by one, each a
/// measurement of its own, by its key (as spec.py's `each` was): each a value
/// that a limit holds, or several (`every`).
#[derive(Clone, PartialEq, Debug)]
pub struct Each {
    keys: Vec<String>,
    values: Vec<Stated>,
}

impl Each {
    /// Each of `values`, named by `names`, a mapping's keys, or else by
    /// their positions counted from `start` (`keyed`): refused, by its
    /// key, for a condition, which a functional check holds every one of,
    /// and for what the caller refused.
    pub fn new(names: Option<Vec<String>>, start: i64, values: Vec<Stated>) -> Result<Each, Fault> {
        let keys = keyed(names, start, values.len(), "each")?;
        for (key, value) in keys.iter().zip(&values) {
            match value {
                Stated::One(Offered::Condition(_)) => {
                    return Err(Fault::Type(format!(
                        "each [{key}]: a functional check holds conditions every one, \
                         expect_true(every(...)), not each"
                    )));
                }
                Stated::One(Offered::Refused(words)) => {
                    return Err(Fault::Type(format!("each [{key}]: {words}")));
                }
                Stated::One(Offered::Given(_)) | Stated::Every(_) => {}
            }
        }
        Ok(Each { keys, values })
    }
}

/// The expectation labelled `label` of what it holds to its limit,
/// `stated`, whose limit holds `holds` beside the use's requirement
/// (`recording::Expectation`): refused for a condition, which a functional
/// check takes, of several by the first's key, and for what the caller
/// refused, in its words.
pub fn expectation(
    label: &str,
    stated: Stated,
    holds: EnumValue<Holds>,
) -> Result<Expectation, Fault> {
    match stated {
        Stated::One(offered) => {
            let given = offered.held(label)?;
            Ok(Expectation::new(
                label,
                false,
                vec![(String::new(), given)],
                holds,
            )?)
        }
        // Of several conditions, the first is named, as every is of one
        // value at least.
        Stated::Every(Every {
            keys,
            values: Several::Conditions(_),
        }) => Err(condition_held(&format!("{label}[{}]", keys[0]))),
        Stated::Every(Every {
            keys,
            values: Several::Given(given),
        }) => Ok(Expectation::new(
            label,
            true,
            keys.into_iter().zip(given).collect(),
            holds,
        )?),
    }
}

/// A bound of a limit as its caller gives it: a quantity, or what the
/// caller refused, in its words after the expectation's label, as "a limit
/// is a quantity, not a number: ...".
#[derive(Clone, PartialEq, Debug)]
pub enum Bound {
    Quantity(Quantity),
    Refused(String),
}

impl Bound {
    /// The quantity, or why it isn't one, of the expectation `label`.
    fn quantity(&self, label: &str) -> Result<&Quantity, Fault> {
        match self {
            Bound::Quantity(quantity) => Ok(quantity),
            Bound::Refused(words) => Err(Fault::Type(format!("{label}: {words}"))),
        }
    }
}

/// A bound of the limits of `each`'s values: the same for every key, or
/// one of each key's own, each by its key's name, as a mapping gives them.
#[derive(Clone, PartialEq, Debug)]
pub enum PerKey<T> {
    Same(T),
    Own(Vec<(String, T)>),
}

impl<T> PerKey<T> {
    /// Its bound at each of `keys`, in their order: the same, or each
    /// key's own, where its keys are `keys`, else refused in the words of
    /// `label`, which name both, sorted, as Python's sorted strs.
    fn at(&self, keys: &[String], label: &str) -> Result<Vec<&T>, Fault> {
        let own = match self {
            PerKey::Same(bound) => return Ok(vec![bound; keys.len()]),
            PerKey::Own(own) => own,
        };
        let mut named: Vec<&str> = own.iter().map(|(name, _)| name.as_str()).collect();
        let mut wanted: Vec<&str> = keys.iter().map(String::as_str).collect();
        // Python orders strs by their code points, as UTF-8 orders bytes.
        named.sort_unstable();
        wanted.sort_unstable();
        let refused = || {
            Fault::from(Error(format!(
                "{label}: a limit's keys {} aren't the values' {}",
                listed(&named),
                listed(&wanted)
            )))
        };
        if named != wanted {
            return Err(refused());
        }
        keys.iter()
            .map(|key| {
                own.iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, bound)| bound)
                    .ok_or_else(refused)
            })
            .collect()
    }
}

/// `names` as Python writes a list of strs: "['outa', 'outb']".
fn listed<S: AsRef<str>>(names: &[S]) -> String {
    let written: Vec<String> = names
        .iter()
        .map(|name| ledare_literals::quoted(name.as_ref()))
        .collect();
    format!("[{}]", written.join(", "))
}

/// Values' expectations, one a key, waiting for their limits (as spec.py's
/// `Expectations` were), each recorded as a measurement of its own, labelled
/// by its key in the label's `{}`.
#[derive(Clone, PartialEq, Debug)]
pub struct Expectations {
    label: String,
    keys: Vec<String>,
    labels: Vec<String>,
    expectations: Vec<Expectation>,
}

impl Expectations {
    /// The expectations of `each`'s values, each labelled by its key in
    /// `label`'s `{}`, which it holds once, whose limits hold `holds`:
    /// refused where two keys name one measurement, and where a key's
    /// expectation is (`expectation`), the first's refusal in the keys'
    /// order.
    pub fn new(each: &Each, label: &str, holds: EnumValue<Holds>) -> Result<Expectations, Fault> {
        if label.matches("{}").count() != 1 {
            return Err(Error(format!(
                "{label}: a label of several values' expectations (`each`) names each by its \
                 key in `{{}}`, once"
            ))
            .into());
        }
        let labels: Vec<String> = each
            .keys
            .iter()
            .map(|key| label.replacen("{}", key, 1))
            .collect();
        let mut sorted: Vec<&String> = labels.iter().collect();
        sorted.sort_unstable();
        if sorted.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(Error(format!(
                "{label}: two keys name one measurement, of {}",
                listed(&labels)
            ))
            .into());
        }
        let expectations = labels
            .iter()
            .zip(&each.values)
            .map(|(named, value)| expectation(named, value.clone(), holds))
            .collect::<Result<_, _>>()?;
        Ok(Expectations {
            label: label.to_string(),
            keys: each.keys.clone(),
            labels,
            expectations,
        })
    }

    /// At least `limit`, by key.
    pub fn at_least(&self, limit: &PerKey<Bound>) -> Result<Vec<Made>, Fault> {
        let limits = limit.at(&self.keys, &self.label)?;
        self.made(|index, expectation, label| {
            Ok(expectation.at_least(limits[index].quantity(label)?)?)
        })
    }

    /// At most `limit`, by key.
    pub fn at_most(&self, limit: &PerKey<Bound>) -> Result<Vec<Made>, Fault> {
        let limits = limit.at(&self.keys, &self.label)?;
        self.made(|index, expectation, label| {
            Ok(expectation.at_most(limits[index].quantity(label)?)?)
        })
    }

    /// From `low` to `high`, by key.
    pub fn between(&self, low: &PerKey<Bound>, high: &PerKey<Bound>) -> Result<Vec<Made>, Fault> {
        let lows = low.at(&self.keys, &self.label)?;
        let highs = high.at(&self.keys, &self.label)?;
        self.made(|index, expectation, label| {
            let low = lows[index].quantity(label)?;
            let high = highs[index].quantity(label)?;
            Ok(expectation.between(low, high)?)
        })
    }

    /// Within `tolerance` of `target`, by key, in absolute terms.
    pub fn within(
        &self,
        target: &PerKey<Bound>,
        tolerance: &PerKey<Bound>,
    ) -> Result<Vec<Made>, Fault> {
        let targets = target.at(&self.keys, &self.label)?;
        let tolerances = tolerance.at(&self.keys, &self.label)?;
        self.made(|index, expectation, label| {
            let target = targets[index].quantity(label)?;
            let tolerance = tolerances[index].quantity(label)?;
            Ok(expectation.within(target, tolerance)?)
        })
    }

    /// Within `fraction` of `target`, by key: each key's fraction a
    /// number as `number` reads it, where its key's limit is made, after
    /// its target, so that the caller's error of one that isn't a number
    /// is raised where spec.py raised it.
    pub fn within_relative<F>(
        &self,
        target: &PerKey<Bound>,
        fraction: &PerKey<F>,
        number: impl Fn(&F) -> Result<f64, Fault>,
    ) -> Result<Vec<Made>, Fault> {
        let targets = target.at(&self.keys, &self.label)?;
        let fractions = fraction.at(&self.keys, &self.label)?;
        self.made(|index, expectation, label| {
            let target = targets[index].quantity(label)?;
            let fraction = number(fractions[index])?;
            Ok(expectation.within_relative(target, fraction)?)
        })
    }

    /// Every key's limit, which `limit` makes of its index, its
    /// expectation and its label: all made, and their values converted
    /// into their units, before any is recorded, so that the first that
    /// can't be, in the keys' order, refuses the statement whole.
    fn made(
        &self,
        mut limit: impl FnMut(usize, &Expectation, &str) -> Result<Made, Fault>,
    ) -> Result<Vec<Made>, Fault> {
        self.expectations
            .iter()
            .zip(&self.labels)
            .enumerate()
            .map(|(index, (expectation, label))| limit(index, expectation, label))
            .collect()
    }
}

/// What a functional check checks (as spec.py's `expect_true` did): one
/// condition, conditions every one (`every`), or values that the report
/// names apart (`each`), which it refuses.
#[derive(Clone, PartialEq, Debug)]
pub enum Checked {
    One(bool),
    Every(Every),
    Each,
}

/// The functional check labelled `label` of `checked`, each condition 1
/// (true) or 0 (false), held to at least 1 (`Made::functional`): refused
/// for several values that aren't conditions, which `expect` holds to a
/// limit, and for `each`'s.
pub fn functional(label: &str, checked: Checked) -> Result<Made, Fault> {
    let figure = |condition: bool| if condition { 1.0 } else { 0.0 };
    match checked {
        Checked::One(condition) => Ok(Made::functional(
            label,
            false,
            vec![(String::new(), figure(condition))],
        )),
        Checked::Every(Every {
            keys,
            values: Several::Conditions(conditions),
        }) => Ok(Made::functional(
            label,
            true,
            keys.into_iter()
                .zip(conditions.into_iter().map(figure))
                .collect(),
        )),
        Checked::Every(_) => Err(Fault::Type(format!(
            "{label}: a functional check takes conditions, not quantities or statistics of \
             Monte Carlo samples, which `expect` holds to a limit"
        ))),
        Checked::Each => Err(Fault::Type(format!(
            "{label}: a functional check holds conditions every one (`every`), not each a \
             measurement (`each`)"
        ))),
    }
}

#[cfg(test)]
#[path = "several_tests.rs"]
mod tests;
