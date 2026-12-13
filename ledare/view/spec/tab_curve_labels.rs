// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes, for tab_curve_test.mjs, the label that Ledare's label writer
//! (`sim_label::label`) gives the voltage of each of a few probes before
//! layout, so that the Curve tab's `roleVectors` is held to the writer's
//! labels rather than to labels written by hand
//! (proposals/done/names_and_terminals.md, "Vector labels"): one line of each,
//! the probe as a role spells it, a tab and its vector's label. A probe's path
//! is its reference's parts (`circuit_references::Reference::split`), as the
//! probe walk resolves it to the identity of the net that it names.

use std::io::Write;
use std::process::ExitCode;

/// The probes, as a role spells them: a net inside the block under test, a
/// net whose name holds a dot, a net inside an instance named by a pin, a
/// bus's net, whose brackets the label escapes, and a net inside a child's
/// instance, `DUT/XBUF/mid` (proposals/done/names_and_terminals.md, step 5).
const PROBES: [&str; 5] = [
    "DUT/mid",
    "DUT/mid.tap",
    "DUT/X1/M1.d",
    "DUT/X1/d[3]",
    "DUT/XBUF/mid",
];

fn main() -> ExitCode {
    let Some(output) = std::env::args().nth(1) else {
        eprintln!("tab_curve_labels: the output's path is required");
        return ExitCode::FAILURE;
    };
    let mut text = Vec::new();
    for probe in PROBES {
        let parts = circuit_references::Reference::split(probe).parts();
        let label = match sim_label::label("voltage", &parts) {
            Ok(label) => label,
            Err(error) => {
                eprintln!("tab_curve_labels: {probe}: {error}");
                return ExitCode::FAILURE;
            }
        };
        writeln!(text, "{probe}\t{label}").expect("written to memory");
    }
    if let Err(error) = std::fs::write(&output, text) {
        eprintln!("tab_curve_labels: {output}: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
