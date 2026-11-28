//! The parity gate of rows/capacitor_units_check_test.py's cases
//! (capacitor_units_cases' `cases`), as lowering_cases' `gate` runs it:
//! each case's requests on each PDK held byte for byte to those that its
//! Python test made at a base, as framework_tests'
//! `rows_capacitor_units_requests_record` recorded them
//! (routing/lowering/cases/gate.rs says how).

use std::process::ExitCode;

/// The tests that it ports: the module's, each of its tests on each PDK a
/// case.
const PORTED: &[&str] = &["ledare.layout.rows.capacitor_units_check_test"];

fn main() -> ExitCode {
    let cases = capacitor_units_cases::cases();
    let named: Vec<(&str, Vec<_>)> = cases
        .iter()
        .map(|(id, requests)| (id.as_str(), requests.clone()))
        .collect();
    lowering_cases::gate::run("capacitor_units_parity", PORTED, &named)
}
