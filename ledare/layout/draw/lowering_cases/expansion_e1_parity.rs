//! The parity gate of `strap_span_drawn_test.py` built in Rust
//! (`expansion_e1_cases::cases`), as `lowering_cases::gate` runs it: each
//! case's requests held byte for byte to those that its Python test made at
//! the base.

use std::process::ExitCode;

fn main() -> ExitCode {
    lowering_cases::gate::run("expansion_e1_parity", &expansion_e1_cases::cases())
}
