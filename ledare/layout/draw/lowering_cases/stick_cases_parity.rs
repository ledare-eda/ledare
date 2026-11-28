//! The parity gate of the Stick lowering cases (`stick_cases::cases`), as
//! `lowering_cases::gate` runs it: each ported case's requests held byte for
//! byte to those that its Python test made at the base.

use std::process::ExitCode;

fn main() -> ExitCode {
    lowering_cases::gate::run("stick_cases_parity", &stick_cases::cases())
}
