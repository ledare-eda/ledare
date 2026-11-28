//! The parity gate of the routing's cases that place rows from declarations
//! (rows_cases' `cases`), as lowering_cases' `gate` runs it: each ported
//! case's requests held byte for byte to those that its Python test made at
//! a base, as the recorder recorded them (routing/lowering/cases/gate.rs
//! says how).

use std::process::ExitCode;

fn main() -> ExitCode {
    lowering_cases::gate::run("rows_cases_parity", &rows_cases::cases())
}
