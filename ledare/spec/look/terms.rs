// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a query reads of each plot (proposals/done/looks.md, "Columns" and "The
//! window"): the terms that its columns read, each a vector of the plot that
//! its simulation's bindings name (columns.rs), and its window, evaluated at
//! a call's condition in s or in Hz, which the check and the tables hold
//! alike to the kinds of analysis that a call runs.

use std::borrow::Cow;
use std::collections::BTreeMap;

use pdk_rust_proto::ledare::Pdk;
use reference_kinds::Kind;
use spec_fixtures::conditions::Condition;
use spec_fixtures::load::Loaded;
use spec_fixtures::scope::{Scope, evaluated};
use spec_format::model::Query;
use spec_format::{Formulas, VOLTAGE, Values};
use spec_runner::stages::Labels;

/// A term that a column reads, a vector of a plot, of its kind.
pub use spec_format::Vector as Term;

/// The labels of `term`'s vectors in a plot of a simulation that `labels`
/// binds: a fixture's net's voltage, a voltage source's current, of a net
/// inside the block, the schematic's or an extracted circuit's, a probe's
/// voltage, by the probe as its type spells it, or else a look's save's, by
/// the save as the look spells it, each one vector; of the voltage at a pin,
/// the simulation's reading of it, its type's or a look's, its nodes'
/// voltages and their weights, whose weighted sum it is
/// (proposals/done/names_and_terminals.md, "In a look"); and of a device's
/// terminal's current, the currents of the meters that a look's own pool adds
/// of its pins, whose sum it is (proposals/done/looks.md, step 15); or why the
/// simulation saves none.
pub fn labels_of<'l>(term: &Term, labels: &'l Labels) -> Result<Labelled<'l>, String> {
    match (term.word, term.kind) {
        (VOLTAGE, kind) if kind.is_connection() => labels
            .reading(&term.name)
            .map(|reading| Labelled::Weighted(Cow::Borrowed(&reading.terms[..]))),
        (VOLTAGE, _) if term.inside() => labels.inside(&term.name).map(Labelled::One),
        (VOLTAGE, _) => labels.net(&term.name).map(Labelled::One),
        (_, Kind::Source) => labels.source(&term.name).map(Labelled::One),
        _ => labels
            .meter(&term.name)
            .map(|found| Labelled::Sum(Cow::Borrowed(found))),
    }
}

/// The vectors that a term reads of a plot: one; of a device's terminal
/// that a look meters, its pins' meters', whose sum it is; or of the voltage
/// at a device's terminal or an instance's port, its nodes', none of the
/// testbench's ground, each with its weight, whose weighted sum it is.
#[derive(Clone, Debug, PartialEq)]
pub enum Labelled<'l> {
    One(&'l str),
    Sum(Cow<'l, [String]>),
    Weighted(Cow<'l, [(Option<String>, f64)]>),
}

/// What a look can do of a net inside the block that a call's type doesn't
/// probe, which its simulation doesn't save, as the check and the tables
/// say it: of a test's query, a query that simulates can save it; of a
/// query that simulates, `own`, whose pool saves each net that the query's
/// columns read (proposals/done/looks.md, step 9), the pool is another look's.
pub fn unsaved(own: bool) -> &'static str {
    if own {
        "the look's own pool saves each net inside the block that a query's columns read, so this pool was planned of another look: build the look's pool again"
    } else {
        "a query that simulates saves it: query the test's measure with simulate"
    }
}

/// What a look can do of a device's terminal that a call's simulation
/// doesn't meter, as the check and the tables say it: of a test's query, a
/// query that simulates can meter it; of a query that simulates, `own`,
/// whose pool meters each terminal that the query's columns read
/// (proposals/done/looks.md, step 15), the pool is another look's.
pub fn unmetered(own: bool) -> &'static str {
    if own {
        "the look's own pool meters each device's terminal that a query's columns read, so this pool was planned of another look: build the look's pool again"
    } else {
        "a query that simulates meters it: query the test's measure with simulate"
    }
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
