// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A simulation's readings of a voltage at a device's terminal or an
//! instance's pin (`Simulation.readings`; proposals/names_and_terminals.md, "A
//! voltage is read where it is named"), each resolved by the reading's walk
//! (`sim_compile_reading`) to the nodes that it reads, on the fixture as it
//! is written, before a look's meters edit it, as probes are walked
//! (`Meters::written`): the deck saves each node among a look's saves
//! ([`saved_paths`]), and the index binds each reading to its nodes and their
//! weights (bindings.rs).

use pdk_rust_proto::ledare::{DiodeClass, diode_class};
use sim_compile_reading::{DiodeSide, Reading, reading_with};

use crate::adapt::ExtractedFixture;
use crate::process::Process;

/// The side of a diode of `cell` that is read, its diffusion's, of the
/// junction of `pdk`'s diode class of the cell; or why there is none, of no
/// PDK too.
fn side(pdk: Option<&Process>, cell: &str) -> Result<Option<DiodeSide>, String> {
    let Some(pdk) = pdk else {
        return Err(format!(
            "no PDK's descriptor says which side of a diode of the cell {cell} is its diffusion"
        ));
    };
    let classes: &[DiodeClass] = &pdk.descriptor.diode_classes;
    let Some(class) = classes.iter().find(|class| class.cell == cell) else {
        return Err(format!(
            "{} has no diode class of the cell {cell}, whose junction says which side is its \
             diffusion",
            pdk.descriptor.name
        ));
    };
    match class.junction.as_known() {
        Some(diode_class::Junction::N_IN_SUBSTRATE) => Ok(Some(DiodeSide::Cathode)),
        Some(diode_class::Junction::P_IN_NWELL) => Ok(Some(DiodeSide::Anode)),
        Some(diode_class::Junction::JUNCTION_UNSPECIFIED) | None => Err(format!(
            "{}'s diode class of the cell {cell} states no junction, which says which side is \
             its diffusion",
            pdk.descriptor.name
        )),
    }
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
