//! The parity gate of plate_reach_check_test.py's cases
//! (plate_reach_check_cases' `cases`), as lowering_cases' `gate` runs it:
//! each case's requests on each PDK held byte for byte to those that its
//! Python test made at a base, as framework_tests'
//! `plate_reach_check_requests_record` recorded them
//! (routing/lowering/cases/gate.rs says how).

use std::process::ExitCode;

/// The tests that it ports: the module's, each of its tests on each PDK a
/// case.
const PORTED: &[&str] = &["ledare.layout.routing.lowering.plate_reach_check_test"];

fn main() -> ExitCode {
    let cases = plate_reach_check_cases::cases();
    let named: Vec<(&str, Vec<_>)> = cases
        .iter()
        .map(|(id, requests)| (id.as_str(), requests.clone()))
        .collect();
    lowering_cases::gate::run("plate_reach_check_parity", PORTED, &named)
}
