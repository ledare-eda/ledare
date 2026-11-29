// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A line's worst ratio and the items at it, as table.py finds and writes
//! them (`_worst`, `Worst`, `_at_worst`): the most of the items' ratios to
//! two significant figures, every item at it, those over their figures
//! first, each in natural order, and those of them above their figure that
//! meet it within the tolerance of the analysis that gave them.

use std::collections::{HashMap, HashSet};

use signoff_table_rust_proto::ledare::signoff::table::{Sentence, Worst as WorstData};

use crate::words::{named, natural, python_max, ratio, sentence};

#[cfg(test)]
#[path = "worst_tests.rs"]
mod tests;

/// A ratio above 1 by no more than this is at its figure: a float's
/// rounding of a figure met exactly, as 1.1 × 3.3 V against 3.63 V,
/// 1.0000000000000002 of it (`_AT_FIGURE`).
pub const AT_FIGURE: f64 = 1e-9;

/// A line's worst ratio, to two significant figures (`top`), the ratio
/// that decided it (`value`), every item at it (`items`), those over their
/// figures first, each in natural order; and those of them above their
/// figure that meet it within the tolerance of the analysis that gave them
/// (`within`), which the line then says (`Worst`). A family that finds a
/// worst of its own, as a least's, makes one with no `within`.
#[derive(Clone, Debug, PartialEq)]
pub struct Worst {
    pub top: String,
    pub value: f64,
    pub items: Vec<String>,
    pub within: Vec<String>,
}

/// The worst ratio of `found`, items with their ratios and whether their
/// test holds them over their figures, and every item at it (`_worst`);
/// None for none, a NaN ratio being none. Where any item is over, the worst
/// is the most of those that are, and the items at it are those over and
/// those at most their figures; where none is, the most of all, and every
/// item at it. Refused where a ratio is (`ratio`), as table.py raises
/// there.
pub fn worst<S: AsRef<str>>(found: &[(S, f64, bool)]) -> Result<Option<Worst>, String> {
    let held: Vec<(&str, f64, bool)> = found
        .iter()
        .filter(|(_, value, _)| !value.is_nan())
        .map(|(item, value, over)| (item.as_ref(), *value, *over))
        .collect();
    if held.is_empty() {
        return Ok(None);
    }
    let above: HashSet<&str> = held
        .iter()
        .filter(|(_, value, _)| *value > 1.0 + AT_FIGURE)
        .map(|(item, _, _)| *item)
        .collect();
    let any_over = held.iter().any(|(_, _, over)| *over);
    let value = python_max(
        held.iter()
            .filter(|(_, _, over)| *over || !any_over)
            .map(|(_, value, _)| *value),
    )?;
    let top = ratio(value)?;
    // The items at the worst, by item, in the order first found, each
    // whether the last of it found is over, as a dict keeps them.
    let mut at: Vec<(&str, bool)> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for &(item, value, over) in &held {
        let at_top = ratio(value)? == top;
        if at_top && (!any_over || over || !above.contains(item)) {
            match index.get(item) {
                Some(&i) => at[i].1 = over,
                None => {
                    index.insert(item, at.len());
                    at.push((item, over));
                }
            }
        }
    }
    let mut keyed: Vec<_> = at
        .into_iter()
        .map(|(item, over)| ((!over, natural(item)), item, over))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    let within = keyed
        .iter()
        .filter(|(_, item, over)| !over && above.contains(item))
        .map(|(_, item, _)| (*item).to_string())
        .collect();
    let items = keyed
        .into_iter()
        .map(|(_, item, _)| item.to_string())
        .collect();
    Ok(Some(Worst {
        top,
        value,
        items,
        within,
    }))
}

/// Whether a figure holds an item, so that its ratio counts toward the
/// worst: one that its report gives, `limit`, 0 of none (`Item.held`,
/// `SignoffFinding`'s convention): of a sign-off hazard's finding, and of
/// an electromigration wire's or cut's current, the limit that a source
/// gives, as table.py's items say it. Of the composer and of the gate.
pub(crate) fn limit_holds(limit: f64) -> bool {
    limit != 0.0
}

/// Whether a figure holds an item, of why none does, `unchecked`, and its
/// figure, `limit`: one that the report gives (`limit_holds`), of no reason
/// against it: a voltage finding's, or a resistor's load, as table.py's
/// `held` reads `limit_ma_per_um`. Of the composer and of the gate.
pub(crate) fn figure_holds(unchecked: &str, limit: f64) -> bool {
    unchecked.is_empty() && limit_holds(limit)
}

/// The distinct `values`, in the order first found, as a Python set of
/// floats keeps them, as the figures of the items at a worst are: two
/// alike where they are equal, as a 0 and a -0 are, the first kept, and a
/// NaN apart from every other, as a report's floats, each a float of its
/// own, are in Python (a NaN equals nothing, so `contains` never finds
/// one).
pub(crate) fn distinct(values: impl IntoIterator<Item = f64>) -> Vec<f64> {
    let mut found: Vec<f64> = Vec::new();
    for value in values {
        if !found.contains(&value) {
            found.push(value);
        }
    }
    found
}

/// The figure that a worst ratio is of, as its line names it and as the
/// proto keeps it: its words, "1.95 V", "its limit", "their figures", "its
/// figure, 0.5 of its class's most V_DS", without "at least "; whether the
/// words say "at least " before them (`said_least`); whether the ratios are
/// of a figure that is the least that a value may be (`least`), each the
/// value's ratio to it, which the proto's `Worst.least` keeps; and, where
/// one figure holds every item at the worst, its value and unit, else 0 and
/// "". The words and the meaning are apart, as table.py names several least
/// figures "their figures", without "at least " (`signoff_line`, narrow
/// poly): the constructors set both, each as one of table.py's forms.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Of {
    pub words: String,
    pub said_least: bool,
    pub least: bool,
    pub figure: f64,
    pub unit: String,
}

impl Of {
    /// Figures that a value may be at most, named in words alone: "its
    /// limit", "their figures", "its figure, 0.5 of its class's most V_DS".
    pub fn words(words: impl Into<String>) -> Of {
        Of {
            words: words.into(),
            ..Of::default()
        }
    }

    /// One figure that a value may be at most, `figure` in `unit`, written
    /// `words` as its family writes it: "1.95 V", "6 mA per µm".
    pub fn figure(words: impl Into<String>, figure: f64, unit: &str) -> Of {
        Of {
            words: words.into(),
            figure,
            unit: unit.to_string(),
            ..Of::default()
        }
    }

    /// One figure that a value may be at least, `figure` in `unit`, written
    /// `words` as its family writes it after "at least ": "3 %", "0.45 µm"
    /// ("Worst 1.1 of at least 3 %").
    pub fn least_figure(words: impl Into<String>, figure: f64, unit: &str) -> Of {
        Of {
            words: words.into(),
            said_least: true,
            least: true,
            figure,
            unit: unit.to_string(),
        }
    }

    /// Figures that a value may be at least, named in words alone, which
    /// table.py writes without "at least ": "their figures", where the
    /// items at the worst have different figures ("Worst 1.1 of their
    /// figures").
    pub fn least_words(words: impl Into<String>) -> Of {
        Of {
            words: words.into(),
            least: true,
            ..Of::default()
        }
    }
}

/// The worst ratio, `worst`, of `of`, its figure, and the items at it, how
/// many where there are more than four; and, where they meet it above it,
/// within the tolerance of the analysis that gave them, that they do:
/// "Worst 1.1 of 0.1 V, `MP: forward V_DB`, which meets it within the
/// tolerance of the analysis that gave it" (`_at_worst`).
pub fn at_worst(worst: &Worst, of: &Of) -> Sentence {
    let mut named_items = named(&worst.items, 3);
    if worst.items.len() > 4 {
        named_items = format!("{} items, {named_items}", worst.items.len());
    }
    let least = if of.said_least { "at least " } else { "" };
    let mut words = format!("Worst {} of {least}{}, {named_items}", worst.top, of.words);
    if !worst.within.is_empty() {
        let one = worst.within.len() == 1;
        let meet = format!(
            "{} it within the tolerance{} of the {} that gave {}",
            if one { "meets" } else { "meet" },
            if one { "" } else { "s" },
            if one { "analysis" } else { "analyses" },
            if one { "it" } else { "them" },
        );
        if worst.within.len() == worst.items.len() {
            words = format!("{words}, which {meet}");
        } else {
            words = format!("{words}; {} {meet}", named(&worst.within, 3));
        }
    }
    sentence(
        words,
        WorstData {
            ratio_words: worst.top.clone(),
            ratio: worst.value,
            least: of.least,
            figure_words: of.words.clone(),
            figure: of.figure,
            unit: of.unit.clone(),
            items: worst.items.clone(),
            within: worst.within.clone(),
            ..WorstData::default()
        },
    )
}
