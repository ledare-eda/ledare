//! The parity gate of native_access_test.py's `NativeAccessTest`, built in
//! Rust (native_access_cases' `cases`), as lowering_cases' `gate` runs it:
//! each case's requests held byte for byte to those that its Python test
//! made at a base, as the recorder recorded them (gate.rs says how).

use std::process::ExitCode;

fn main() -> ExitCode {
    lowering_cases::gate::run("native_access_parity", &native_access_cases::cases())
}
