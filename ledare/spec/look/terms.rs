// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a query reads of each plot (proposals/looks.md, "Columns" and "The
//! window"): its columns' bare terms, each a vector of the plot that its
//! simulation's bindings name, and its window, evaluated at a call's
//! condition in s or in Hz, which the check and the tables hold alike to
//! the kinds of analysis that a call runs.

use std::collections::BTreeMap;

use pdk_rust_proto::ledare::Pdk;
use quantity::evaluator::Node;
use spec_fixtures::conditions::Condition;
use spec_fixtures::load::Loaded;
use spec_fixtures::scope::{Scope, evaluated};
use spec_format::model::Query;
use spec_format::{CURRENT, Formulas, VOLTAGE, Values, look_tree, vector_of};
use spec_runner::stages::Labels;

/// A column's bare term: its word, `v` or `i`, and what it names, a net or
/// a voltage source of the fixture, `outp` or `VDD`, or a path inside the
/// block under test, `DUT/tail`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    pub word: &'static str,
    pub name: String,
}

impl Term {
    /// Its column's name in a plot's table, as the look writes the term
    /// without its quotes: `v(outp)`, `i(VDD)`, `v(DUT/tail)`.
    pub fn column(&self) -> String {
        format!("{}({})", self.word, self.name)
    }

    /// Whether it names a path inside the block under test.
    pub fn inside(&self) -> bool {
        self.name.contains('/')
    }

    /// The label of its vector in a plot of a simulation that `labels`
    /// binds: a fixture's net's voltage, a voltage source's current, or a
    /// probe's voltage, by the probe as its type spells it; or why the
    /// simulation saves none.
    pub fn label<'l>(&self, labels: &'l Labels) -> Result<&'l str, String> {
        match (self.word, self.inside()) {
            (VOLTAGE, false) => labels.net(&self.name),
            (VOLTAGE, true) => labels.probe(&self.name),
            (CURRENT, false) => labels.source(&self.name),
            _ => Err(format!(
                "{} reads the current into a device's terminal, which no test's pool saves",
                self.column()
            )),
        }
    }
}

/// What a look can do of a net inside the block that a call's type doesn't
/// probe, which its simulation doesn't save, as the check and the tables
/// say it: of a query that simulates, `own`, in the look's own pool, which
/// saves none of its own before step 9 of the proposal, read another net;
/// of a test's query, a query that simulates can save it.
pub fn unsaved(own: bool) -> &'static str {
    if own {
        "a look's save of a net that its type doesn't probe comes in step 9 of proposals/looks.md: read a net that its type probes, or the fixture's"
    } else {
        "a query that simulates can save it (proposals/looks.md, step 9)"
    }
}

/// The bare terms of `query`'s columns, in their order; a column that isn't
/// one, which the format's check refuses, left out.
pub fn terms(query: &Query) -> Vec<Term> {
    query
        .columns
        .iter()
        .filter_map(|column| {
            let converted = look_tree(column.value.as_option()?).ok()?;
            let Node::Name(path) = &converted.tree.node else {
                return None;
            };
            vector_of(path).map(|(word, name)| Term {
                word,
                name: name.to_string(),
            })
        })
        .collect()
}

/// The axis that a window is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// A transient's time, in s.
    Time,
    /// An AC analysis's frequency, in Hz.
    Frequency,
}

impl Axis {
    /// Its unit.
    pub fn unit(self) -> &'static str {
        match self {
            Axis::Time => "s",
            Axis::Frequency => "Hz",
        }
    }

    /// The role of the plot whose axis it is.
    pub fn role(self) -> &'static str {
        match self {
            Axis::Time => "tran",
            Axis::Frequency => "ac",
        }
    }
}

/// A query's window at a call's condition: its start and its stop in its
/// axis's unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub start: f64,
    pub stop: f64,
    pub axis: Axis,
}

/// `query`'s window at `condition`, of `loaded`'s block on `pdk`, its
/// expressions read through the look's `formulas` of `look_file`; none of a
/// query without one; or why it doesn't evaluate, or its start is after its
/// stop.
pub fn window(
    query: &Query,
    condition: &Condition,
    loaded: &Loaded,
    formulas: &Formulas,
    look_file: &str,
    pdk: &Pdk,
) -> Result<Option<Window>, String> {
    let Some(written) = query.window.as_option() else {
        return Ok(None);
    };
    let values = Values::new(formulas, look_file);
    let none = BTreeMap::new();
    let scope = Scope {
        messages: &loaded.messages,
        condition,
        vdd: condition.vdd(pdk)?,
        local: &none,
        formulas: &values,
        block: None,
    };
    let mut bounds = Vec::with_capacity(2);
    for bound in [&written.start, &written.stop] {
        let bound = bound
            .as_option()
            .ok_or_else(|| "a window without its two bounds".to_string())?;
        let value = evaluated(bound, &scope, look_file)?;
        let axis = if quantity::same_dimension(&value.unit, "s") == Ok(true) {
            Axis::Time
        } else if quantity::same_dimension(&value.unit, "Hz") == Ok(true) {
            Axis::Frequency
        } else {
            return Err(format!(
                "its window is in {}, of no plot's axis",
                value.unit
            ));
        };
        let converted = quantity::convert(value.value, &value.unit, axis.unit())
            .map_err(|error| error.to_string())?;
        bounds.push((converted, axis));
    }
    let [(start, axis), (stop, _)] = bounds[..] else {
        return Err("a window without its two bounds".to_string());
    };
    if start > stop {
        return Err(format!(
            "its window starts at {start} {unit} after it stops at {stop} {unit}",
            unit = axis.unit()
        ));
    }
    Ok(Some(Window { start, stop, axis }))
}
