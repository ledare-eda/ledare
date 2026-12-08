// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What Ledare's planning reads of the ngspice simulator, its
//! `ledare.SimulatorFacts` (ledare/pdk/simulator_facts.proto), of its
//! configuration, `ledare.Simulation` (ledare/pdk/simulation.proto), so that
//! each fact is stated once, in the configuration, and the framework reads
//! no setting of ngspice's (decisions/pdks_and_tools.md, "What Ledare's
//! planning reads of a simulator is `SimulatorFacts`, ...").

use simulation_rust_proto::ledare::toolbox::ngspice::Simulation;
use simulation_rust_proto::ledare::toolbox::ngspice::mismatch_cell::Form;
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use simulator_facts_rust_proto::ledare::simulator_facts::{Added, Corner};

#[cfg(test)]
#[path = "facts_tests.rs"]
mod tests;

/// The facts of `simulation`, the ngspice simulator's configuration: its
/// samples a session, `monte_carlo_session`, or 1 where it is unset; its
/// corners' and their passive corners' names; each cell whose mismatch the
/// copy of its models adds, with its coefficient; and every cell whose
/// mismatch its models draw, add or restore; each in the configuration's
/// order.
///
/// # Errors
///
/// The words of a configuration that states a negative number of samples
/// a session.
pub fn facts(simulation: &Simulation) -> Result<SimulatorFacts, String> {
    let samples = match simulation.monte_carlo_session {
        0 => 1,
        given => u32::try_from(given).map_err(|_| {
            format!("monte_carlo_session is {given}, where it is a number of samples a session")
        })?,
    };
    Ok(SimulatorFacts {
        samples,
        corners: (simulation.corners.iter())
            .map(|corner| Corner {
                name: corner.name.clone(),
                passive_corners: (corner.passive_corners.iter())
                    .map(|passive| passive.name.clone())
                    .collect(),
                ..Default::default()
            })
            .collect(),
        added: (simulation.mismatch_cells.iter())
            .filter_map(|cell| match &cell.form {
                Some(Form::Added(added)) => Some(Added {
                    cell: cell.cell.clone(),
                    coefficient: added.coefficient.clone(),
                    ..Default::default()
                }),
                Some(Form::Restored(_)) | None => None,
            })
            .collect(),
        mismatch_cells: (simulation.mismatch_cells.iter())
            .map(|cell| cell.cell.clone())
            .collect(),
        ..Default::default()
    })
}
