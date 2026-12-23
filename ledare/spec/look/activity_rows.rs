// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An activity's query's rows (proposals/done/looks.md, step 7; "The tables"), of
//! the electromigration pool, which simulates each activity once at each
//! condition of the block's use, of the netlist that the pool simulates:
//!
//! - **A row of `calls.arrow` for each condition that it exports**, keyed by
//!   the query and `<activity>/<index>`, of pool `electromigration` and
//!   netlist the one that the pool simulates, `extracted` of a block with a
//!   layout, whatever the target's `postlayout`; its condition
//!   as the use writes it, and as its stored entry simulated it, which
//!   differ in their passive corner where the entry stands for several
//!   conditions that differ only in it. It has no figures: what sign-off
//!   reads of it is in its report. Its status is `measured`, or, where its
//!   stored entry's session records an analysis of it as failed, `aborted`
//!   or `failed after`, with ngspice's words and the log's tail
//!   (proposals/done/looks.md, step 11).
//! - **Its plots are its stored entry's**, found by the entry's invocation in
//!   the pool's plan, `bench/<k>`, so that the conditions that share a
//!   stored entry share its plot, and within a query name one file of it
//!   (`Reading::plots`, by its file and rows). Its plot is its transient's,
//!   stored from two of its greatest steps before its last period, or whole
//!   where the compiler can't be sure of what ngspice stores, and its window
//!   is in the transient's own time.
//! - **Its terms inside the block are found by what its stored entry
//!   publishes of their paths** (`Reading::label`, `activities::published`),
//!   and of the bias point by the same, in its capture
//!   (`Reading::captured`).
//! - **A computed column is evaluated over the stored entry's plot's rows**,
//!   or over its capture's one row (columns.rs; proposals/done/looks.md, step
//!   13), at the condition that the entry simulated, its call's
//!   `simulated_*`; an activity's plot is a transient's, which holds no
//!   complex value.

use std::collections::HashMap;

use entries_rust_proto::ledare::ElectromigrationEntries;
use pdk_rust_proto::ledare::Pdk;
use spec_fixtures::load::Loaded;
use spec_format::model::{Look, element};
use spec_format::{At, Formulas};

use super::bias::DeviceRow;
use super::{CallRow, Files, Given, PlotRow, Reading, Shared, call_failure};
use crate::Fault;
use crate::activities::{ChosenActivity, stored as stored_entry};
use crate::columns::{Columns, Context};
use crate::pool::Stored;
use crate::terms::window;

/// An activity's query's rows of `calls.arrow`, `plots.arrow` and
/// `devices.arrow`.
pub(super) type ActivityRows<'c> = (Vec<CallRow<'c>>, Vec<PlotRow>, Vec<DeviceRow>);

/// The rows of `asked`, an activity's query of `look`, of what the
/// electromigration pool stored, `stored`, and published of its entries,
/// `entries`, its plots' files written into `files`; or its first fault, by
/// its name.
#[allow(clippy::too_many_arguments)]
pub(super) fn rows<'c>(
    look: &Look,
    asked: &'c ChosenActivity,
    loaded: &Loaded,
    stored: &Stored,
    entries: &ElectromigrationEntries,
    given: &Given,
    pdk: &Pdk,
    formulas: &Formulas,
    files: &mut Files,
) -> Result<ActivityRows<'c>, Vec<Fault>> {
    let query = asked.query;
    let name = &query.name;
    let place = At::of(&query.place);
    let fault = |why: String| (place, format!("query {name}: {why}"));
    let columns = Columns::of(look, query);
    let context = Context {
        loaded,
        formulas,
        look_file: given.look_file,
        pdk,
    };
    let dut = dut_of(loaded, asked.activity);
    let pins = crate::pins_of(crate::schematic_of(&loaded.block));
    let mut calls = Vec::new();
    let mut plots = Vec::new();
    let mut devices = Vec::new();
    // Each stored plot's file, by its path, its rows and what its columns
    // read alike at every row, which the conditions that share a stored
    // entry share where those are the same.
    let mut named: Shared = HashMap::new();
    for call in &asked.calls {
        let entry = stored_entry(entries, &call.stored).ok_or_else(|| {
            vec![fault(format!(
                "the electromigration pool publishes no stored entry {}, which simulates call {}",
                call.stored, call.id
            ))]
        })?;
        let Some(invocation) = stored.invocations.get(&call.stored) else {
            return Err(vec![fault(format!(
                "the electromigration pool planned no stored entry {}, which simulates call {}",
                call.stored, call.id
            ))]);
        };
        let mut row = CallRow::of_activity(name, call, entries.extracted);
        row.failed = call_failure(stored, &invocation.history)
            .map_err(|why| vec![fault(format!("call {}: {why}", call.id))])?;
        calls.push(row);
        // A capture has no axis, so a query of the bias point is exported
        // whole and its window isn't evaluated, as a test's query's isn't
        // (proposals/done/looks.md, step 13).
        let window = if query.keep_bias_point {
            None
        } else {
            window(query, &call.written, loaded, formulas, given.look_file, pdk)
                .map_err(|why| vec![fault(format!("at call {}, {why}", call.id))])?
        };
        for history in &invocation.history {
            for (place, &position) in history.simulations.iter().enumerate() {
                let simulated = stored
                    .stages
                    .simulated(history.stage, position)
                    .map_err(|why| vec![fault(format!("call {}: {why}", call.id))])?;
                let read = Reading {
                    call: &call.id,
                    condition: &call.simulated,
                    own: false,
                    entry: Some(entry),
                    stage: history.stage,
                    place,
                    simulated: &simulated,
                    columns: &columns,
                    context: &context,
                    window,
                    pins: &pins,
                };
                if query.keep_bias_point {
                    // The operating point that the session kept after its
                    // transient, in place of its plot.
                    let (row, listed) = read
                        .capture(stored, files, &mut named, name, &dut)
                        .map_err(|why| vec![fault(why)])?;
                    plots.push(row);
                    devices.extend(listed);
                } else {
                    plots.extend(
                        read.plots(stored, files, &mut named, name)
                            .map_err(|why| vec![fault(why)])?,
                    );
                }
            }
        }
    }
    Ok((calls, plots, devices))
}

/// The element of the block under test of the fixture of `loaded`'s spec's
/// activity `activity`, through its bench: the first of a fixture of
/// several, `DUT` where the bench gives none, as a test's query takes it
/// (`tables::dut_of`).
fn dut_of(loaded: &Loaded, activity: &str) -> String {
    let fixture = loaded
        .spec
        .activities
        .iter()
        .find(|found| found.name == activity)
        .and_then(|found| found.fixture.as_option())
        .and_then(|used| used.fixture.as_option())
        .and_then(|fixture| {
            loaded
                .bench
                .fixtures
                .iter()
                .find(|found| found.name == fixture.name)
        });
    fixture
        .and_then(|fixture| {
            fixture
                .elements
                .iter()
                .find(|element| matches!(element.kind, Some(element::Kind::Dut(_))))
        })
        .map_or_else(|| "DUT".to_string(), |element| element.name.clone())
}
