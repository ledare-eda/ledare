// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Command-line table of the layout-check tests' programs (`reading` and
//! `answers_reading`; proposals/done/layout_in_rust.md, steps 19d-1 and 19e):
//! `reading`'s subcommands and their options, parsed by the sign-off
//! programs' shared parser, the crate `signoff_command`, in the tests'
//! programs' style (`READING_STYLE`).
//!
//! Each program takes a subcommand followed by exact `--option=value` flags
//! (stored, the last given winning, or appended). Argument files
//! (`@<rlocation>`, one argument per line) are expanded by
//! `program::command_line` before parsing. `-h` and `--help` are refused
//! with the parser's single-line usage and exit status 2. CPython
//! `argparse` quirks (prefix abbreviations, `--flag value`, `--`, chained
//! short flags, Unicode `-١` negative-number matching, and `COLUMNS` /
//! terminal-width wrapping) are not reproduced (decisions/layout_library.md,
//! "The Rust programs behave as Rust programs: ...").

pub use signoff_command::{Arguments, Option_, Program, Refused, parse, refused};

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;

/// `reading`'s commands, in declaration order.
pub const COMMANDS: [&str; 12] = [
    "lvs",
    "symmetry",
    "matching",
    "electromigration",
    "voltages",
    "resistor_currents",
    "preferred_resistor_currents",
    "high_voltage_wells",
    "poly_currents",
    "narrow_poly",
    "hot_carriers",
    "diode_bias",
];

/// `reading`'s parser table.
pub const READING: Program = Program {
    commands: &COMMANDS,
    options,
};

/// The options of `command` in `reading`.
fn options(command: &str) -> Vec<Option_> {
    let store = |name: &'static str| Option_::stored(name, true);
    let append = Option_::appended;
    let taking = || {
        vec![
            append("--declined-estimate"),
            append("--estimate-override"),
            append("--estimate-figure"),
        ]
    };
    let mut found = vec![Option_::help(), store("--report")];
    match command {
        "lvs" => found.push(store("--netgen_report")),
        "symmetry" => found.push(append("--listed")),
        "matching" => {
            found.push(append("--listed"));
            found.extend(taking());
        }
        "electromigration" => {
            found.extend(taking());
            found.extend([
                store("--block"),
                append("--listed"),
                append("--listed-child"),
            ]);
        }
        "voltages" => {
            found.extend(taking());
            found.extend([
                store("--block"),
                append("--listed"),
                append("--transient-figures"),
            ]);
        }
        "resistor_currents" | "preferred_resistor_currents" | "high_voltage_wells" => {
            found.extend([store("--block"), append("--listed")]);
        }
        _ => {
            found.extend(taking());
            found.extend([store("--block"), append("--listed")]);
        }
    }
    found
}
