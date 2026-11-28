//! The parity gate of native_access_test.py's `ContactCutsTest` and
//! `CutChoicesTest` built in Rust (contact_cuts_cases' `cases`), as
//! lowering_cases' `gate` runs it: each case's requests held byte for byte
//! to those that its Python test made at a base, as the recorder recorded
//! them (routing/lowering/cases/gate.rs says how).

use std::process::ExitCode;

fn main() -> ExitCode {
    let cases = contact_cuts_cases::cases();
    let named: Vec<(&str, Vec<_>)> = cases
        .iter()
        .map(|(name, requests)| (name.as_str(), requests.clone()))
        .collect();
    lowering_cases::gate::run("contact_cuts_parity", &named)
}
