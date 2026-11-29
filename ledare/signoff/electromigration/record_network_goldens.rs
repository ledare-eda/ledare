// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Records the goldens of the network's golden cells (network_golden_cells.rs)
//! as network_goldens.rs, which network_cases_tests.rs compares the crate's
//! networks with: run it once where a change is meant to move them, never
//! from the test that reads them.
//!
//!     bazel run //ledare/signoff/electromigration:record_network_goldens \
//!         > ledare/signoff/electromigration/network_goldens.rs

// The cells' helpers that the tests alone use.
#[allow(dead_code)]
mod network_cells;
mod network_golden_cells;

fn main() {
    let tech = network_cells::tech();
    println!("//! The goldens of the network's golden cells (network_golden_cells.rs),");
    println!("//! as record_network_goldens.rs recorded them: a cell's networks'");
    println!("//! description's SHA-256, or the words of what their build raised.");
    println!();
    println!("pub const GOLDENS: &[(&str, &str)] = &[");
    for (name, made) in network_golden_cells::FIXTURES {
        let golden = network_golden_cells::golden(&made(&tech));
        println!("    ({name:?}, {golden:?}),");
    }
    println!("];");
}
