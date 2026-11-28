//! The parity gate of lowered_graphs_test.py built in Rust
//! (lowered_graphs_cases' `cases`), as lowering_cases' `gate` runs it: each
//! case's requests held byte for byte to those that its Python test made at
//! a base, as the recorder recorded them (routing/lowering/cases/gate.rs
//! says how).

use std::process::ExitCode;

fn main() -> ExitCode {
    let cases = lowered_graphs_cases::cases();
    let named: Vec<(&str, Vec<_>)> = cases
        .iter()
        .map(|(name, requests)| (name.as_str(), requests.clone()))
        .collect();
    lowering_cases::gate::run("lowered_graphs_parity", &named)
}
