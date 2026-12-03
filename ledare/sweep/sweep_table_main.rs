// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The table program of a sweep of Bazel targets, `<name>_all`'s and the
//! reader's, `<name>_table` (the crate `sweep_table`).

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(sweep_table::main(&argv));
}
