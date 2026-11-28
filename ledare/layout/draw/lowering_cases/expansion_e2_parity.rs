//! The parity gate of the first 36 `lowered_test.py` cases built in Rust
//! (`expansion_cases::e2_cases`), as `lowering_cases::gate` runs it: each
//! case's requests held byte for byte to those that its Python test made at
//! the base (`//framework_tests:lowering_requests_record`).

use std::process::ExitCode;

fn main() -> ExitCode {
    lowering_cases::gate::run("expansion_e2_parity", &expansion_cases::e2_cases())
}
