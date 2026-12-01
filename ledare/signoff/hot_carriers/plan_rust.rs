// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The planner of the hot carrier check's pool of channels in Rust
//! (proposals/done/measurement_api.md, step 7c), the crate
//! `signoff_layout_pools`' `channels_plan`, which says what it takes.

fn main() -> std::process::ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    signoff_layout_pools::channels_plan::main(&argv)
}
