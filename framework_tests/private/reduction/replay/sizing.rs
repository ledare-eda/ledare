// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A private replacement for the DUT action in the comparison pool only.
//! Always run the real action first, including its checks and annotations.
//! The regular extraction, block, spec pool and sign-off reports are inputs
//! or independent targets. None takes a file from this experiment.

use std::{env, fs, process::Command};

use buffa::Message;
use dut_rust_proto::ledare::dut::BlockUnderTest;
use reduction_experiment::{Method, apply};
use simulations_rust_proto::ledare::sim::StageSimulations;

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let mut paths = args.iter().filter_map(|s| s.strip_prefix("--out="));
    let out = paths.next().unwrap();
    assert!(paths.next().is_none());
    assert!(args.iter().any(|a| a.starts_with("--extraction=")));
    let files = runfiles::Runfiles::create().unwrap();
    let binary = runfiles::rlocation!(files, env!("ORIGINAL_DUT")).unwrap();
    assert!(Command::new(binary).args(&args).status().unwrap().success());
    let mut block: BlockUnderTest = build_decode::decode(&fs::read(out).unwrap()).unwrap();

    // Planning has not happened yet. The paired test checks afterwards
    // that neither side used any internal observations or broken terminals.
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
    if !args.iter().any(|a| a == "--no-coupling") {
        block.coupling = dut_records::coupling::wiring_coupling(
            &block.dut.testbench,
            block.schematic.as_option(),
        )
        .unwrap();
    }
    let note = format!(
        "RC sizing experiment {} nodes/{} cards to {} nodes/{} cards. Keep the original extraction for sign-off.",
        old.nodes, old.cards, new.nodes, new.cards
    );
    block.report.get_or_insert_default().resting.push(note);
    fs::write(out, block.encode_to_vec()).unwrap();
}
