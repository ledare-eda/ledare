// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Apply the sizing model to the copy used by a private spec pool.

use dut_rust_proto::ledare::dut::BlockUnderTest;
use reduction_experiment::{Method, apply};
use simulations_rust_proto::ledare::sim::StageSimulations;

/// Reduce the copied extraction. A pool with coupling tests also needs
/// its layout coupling table from precisely these cards.
pub fn reduce(block: &mut BlockUnderTest, coupling: bool) {
    // The paired test checks the plans for observations in rewritten modules.
    let mut stage = StageSimulations::default();
    stage.fixtures.push(block.dut.as_option().unwrap().clone());
    let old = apply(&mut stage, Method::Full);
    let sizing = match array_model::apply(&mut stage.fixtures[0], &block.pdk) {
        array_model::Trial::Wiring => Method::Automatic,
        // Full counts the current cards without further changes.
        array_model::Trial::Full | array_model::Trial::Reduced { .. } => Method::Full,
    };
    let new = apply(&mut stage, sizing);
    *block.dut.get_or_insert_default() = stage.fixtures.pop().unwrap();
    // A spec can read layout().coupling alongside its simulations.
    // Recompute the table from the same cards the trial will simulate.
    if coupling {
        block.coupling = dut_records::coupling::wiring_coupling(
            &block.dut.testbench,
            block.schematic.as_option(),
        )
        .unwrap();
    }
    let status = if new.cards == old.cards {
        " Kept the full extraction."
    } else {
        ""
    };
    let note = format!(
        "RC sizing experiment {} nodes/{} cards to {} nodes/{} cards.{status} Keep the original extraction for sign-off.",
        old.nodes, old.cards, new.nodes, new.cards
    );
    block.report.get_or_insert_default().resting.push(note);
}
