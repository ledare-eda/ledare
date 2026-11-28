//! The parity gate of notch_check_test.py's case (rows_cases' notch
//! `check_cases`), as lowering_cases' `gate` runs it: its request on each
//! PDK held byte for byte to the one that its Python test made at a base,
//! as framework_tests' `notch_check_requests_record` recorded it
//! (routing/lowering/cases/gate.rs says how).

use std::process::ExitCode;

/// The tests that it ports: the module's, its test on each PDK a case.
const PORTED: &[&str] = &["ledare.layout.routing.lowering.notch_check_test"];

fn main() -> ExitCode {
    let cases = rows_cases::notch::check_cases();
    let named: Vec<(&str, Vec<_>)> = cases
        .iter()
        .map(|(id, requests)| (id.as_str(), requests.clone()))
        .collect();
    lowering_cases::gate::run("notch_check_parity", PORTED, &named)
}
