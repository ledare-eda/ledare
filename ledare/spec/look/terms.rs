// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a query reads of each plot (proposals/done/looks.md, "Columns" and "The
//! window"): the terms that its columns read, each a vector of the plot that
//! its simulation's bindings name (columns.rs), and its window, evaluated at
//! a call's condition in s or in Hz, which the check and the tables hold
//! alike to the kinds of analysis that a call runs.

use std::collections::BTreeMap;

use pdk_rust_proto::ledare::Pdk;
use spec_fixtures::conditions::Condition;
use spec_fixtures::load::Loaded;
use spec_fixtures::scope::{Scope, evaluated};
use spec_format::model::Query;
use spec_format::{CURRENT, Formulas, VOLTAGE, Values};
use spec_runner::stages::Labels;

/// A term that a column reads: its word, `v` or `i`, and what it names, a
/// net or a voltage source of the fixture, `outp` or `VDD`, or a path
/// inside the block under test, `DUT/tail`.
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

    /// The labels of its vectors in a plot of a simulation that `labels`
    /// binds: a fixture's net's voltage, a voltage source's current, of a
    /// net inside the block a probe's voltage, by the probe as its type
    /// spells it, or else a look's save's, by the save as the look spells
    /// it, each one vector; of a device's terminal's or an instance's pin's
    /// voltage that the simulation reads, its type's or a look's, its nodes'
    /// voltages and their weights, whose weighted sum it is
    /// (proposals/names_and_terminals.md, "In a look"); and of a device's
    /// terminal's current, the currents of the meters that a look's own pool
    /// adds of its pins, whose sum it is (proposals/done/looks.md, step 15);
    /// or why the simulation saves none.
    pub fn labels<'l>(&self, labels: &'l Labels) -> Result<Labelled<'l>, String> {
        match (self.word, self.inside()) {
            (VOLTAGE, false) => labels.net(&self.name).map(Labelled::One),
            (VOLTAGE, true) => match labels.reading(&self.name) {
                Ok(reading) => Ok(Labelled::Weighted(&reading.terms)),
                // A net's path, or after layout an extracted block's node
                // of a pin's form that the block's schematic doesn't name,
                // which a look saves.
                Err(unread) => labels
                    .inside(&self.name)
                    .map(Labelled::One)
                    .map_err(|unsaved| if self.pin() { unread } else { unsaved }),
            },
            (CURRENT, false) => labels.source(&self.name).map(Labelled::One),
            _ => labels.meter(&self.name).map(Labelled::Sum),
        }
    }

    /// Whether it names a path inside the block under test whose leaf is a
    /// pin's form, `DUT/M1.g`, `DUT/X1.out`, where a net's is an identifier.
    pub fn pin(&self) -> bool {
        self.inside()
            && circuit_references::PinForm::split(
                circuit_references::Reference::split(&self.name).leaf,
            )
            .is_some()
    }
}

/// The vectors that a term reads of a plot: one; of a device's terminal
/// that a look meters, its pins' meters', whose sum it is; or of the voltage
/// at a device's terminal or an instance's pin, its nodes', none of the
/// testbench's ground, each with its weight, whose weighted sum it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Labelled<'l> {
    One(&'l str),
    Sum(&'l [String]),
    Weighted(&'l [(Option<String>, f64)]),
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
