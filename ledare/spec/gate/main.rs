// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The solver-gate CLI (`//ledare/spec/gate:pool_gate`).

use std::process::ExitCode;

fn main() -> ExitCode {
    pool_gate::cli::main_entry()
}
