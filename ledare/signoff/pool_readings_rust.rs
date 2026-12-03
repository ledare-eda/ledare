// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The program of the readings of the checks that read the
//! electromigration check's pool in Rust (proposals/done/measurement_api.md,
//! step 7c), the crate `signoff_layout_pools`' `pool_readings`, which says
//! what it takes.

fn main() -> std::process::ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    // SAFETY: Bazel runs this program as an action whose command line names
    // its inputs, the solver target's outputs among them, which no build
    // modifies or truncates while the action runs.
    unsafe { signoff_layout_pools::pool_readings::main(&argv) }
}
