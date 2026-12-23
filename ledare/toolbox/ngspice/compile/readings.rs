// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A simulation's readings of a voltage at a device's terminal or an
//! instance's port (`Simulation.readings`;
//! proposals/done/names_and_terminals.md, "A voltage is read where it is
//! named"), each resolved by the reading's walk (`sim_compile_reading`) to the
//! nodes that it reads, on the fixture as it is written, before a look's meters
//! edit it, as probes are walked (`Meters::written`): the deck saves each node
//! among a look's saves ([`saved_paths`]), and the index binds each reading to
//! its nodes and their weights (bindings.rs).

use ledare_literals::quoted;
use sim_compile_reading::{DiodeSide, Reading, diode_side, reading_with};

use crate::adapt::ExtractedFixture;
use crate::process::Process;

/// The side of a diode of `cell` that is read, its diffusion's, of the
/// junction of `pdk`'s diode class of the cell (`sim_compile_reading::
/// diode_side`); or why there is none, of no PDK too.
fn side(pdk: Option<&Process>, cell: &str) -> Result<Option<DiodeSide>, String> {
    let Some(pdk) = pdk else {
        return Err(format!(
            "no PDK's descriptor says which side of a diode of the cell {cell} is its diffusion"
        ));
    };
    diode_side(&pdk.descriptor, cell)
}

/// Each of `readings`, the paths of a simulation's readings, resolved on
/// `fixture` as it is written, before a look's meters edit it, by the
/// records of each module of cards that it carries, its schematic, its
/// places, its pools and its pins, and the junctions of `pdk`'s diode
/// classes, which a reading of a diode's terminal reads. A meter's edit
/// renames the extracted block's copy and moves its records with it, so the
/// walk, of the modules' names as written, reads them before it; the deck
/// saves and binds each node as written, a node that a meter carries up as
/// the testbench's net that it is (`Meters::lifted`, bindings.rs).
///
/// # Errors
///
/// The reading's walk's refusal of the first that it refuses.
pub fn resolved(
    fixture: &ExtractedFixture,
    readings: &[String],
    pdk: Option<&Process>,
) -> Result<Vec<Reading>, String> {
    readings
        .iter()
        .map(|path| {
            reading_with(
                &fixture.testbench,
                |module| fixture.records(module),
                path,
                |cell| side(pdk, cell),
            )
        })
        .collect()
}

/// The paths of the nodes inside instances that `readings` read, as a
/// probe writes one, `DUT/opb.t3`, which the deck saves among a look's
/// saves; of a net of the testbench's own, which every deck saves, and of
/// its ground, none.
pub fn saved_paths(readings: &[Reading]) -> Vec<String> {
    readings
        .iter()
        .flat_map(|reading| &reading.terms)
        .filter_map(|term| term.node.as_ref().and_then(|node| node.path()))
        .collect()
}

/// `saves`, a look's, and the paths of the nodes that `readings` read, each
/// once, in their order: what the deck saves after the probes.
pub fn saving(saves: &[String], readings: &[Reading]) -> Vec<String> {
    let mut found = saves.to_vec();
    for path in saved_paths(readings) {
        if !found.contains(&path) {
            found.push(path);
        }
    }
    found
}

/// Refuses any top-level net in `unsaved_nets` that a resolved reading in
/// `readings` reads at the testbench's top level (since top-level readings
/// rely on the testbench's automatic top-level net saves).
pub fn check_unsaved_nets(readings: &[Reading], unsaved_nets: &[String]) -> Result<(), String> {
    if unsaved_nets.is_empty() || readings.is_empty() {
        return Ok(());
    }
    for reading in readings {
        for term in &reading.terms {
            if let Some(node) = &term.node
                && node.path().is_none()
                && unsaved_nets.contains(&node.node)
            {
                return Err(format!(
                    "a simulation reads top-level net {} and also omits it in unsaved_nets",
                    quoted(&node.node)
                ));
            }
        }
    }
    Ok(())
}
