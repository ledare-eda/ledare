// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes to `--output=` the Rust's writing of each figure of `TABLE`
//! (display.rs), which the views' script's own is held to
//! (js/format_test.mjs): the tie of the two twins.

use std::fmt::Write as _;
use std::process::ExitCode;

use view_common::display;

/// Values and their units, as the quantities' library writes them: of
/// every size the page shows, signs, zero, prefixes, degrees, decibels, an
/// area, a ratio, and numbers that round up to the next digit.
const TABLE: &[(f64, &str)] = &[
    (0.0, "V"),
    (1.0, "V"),
    (1.62, "V"),
    (9.99951, "V"),
    (-0.5, "V"),
    (-40.0, "degC"),
    (80.63, "deg"),
    (30.0, "dB"),
    (-3.0103, "dB"),
    (1e-12, "F"),
    (4.7e-9, "F"),
    (12345.678, "Hz"),
    (2.5e9, "Hz"),
    (-1.234e-5, "A"),
    (999.96, "mV"),
    (277.2, "um^2"),
    (0.123456, "1"),
    (1.5e-5, "1"),
    (2.0e7, "1"),
    (-123456.0, "1"),
    (0.05, "LSB"),
    (-0.0025, "LSB"),
    (0.5, "%"),
    (50.0, "ppm"),
    (0.97, "V/V"),
    (0.9803, "V/V"),
    (1.34e-9, "V/V"),
    (-1.662e-10, "V/V"),
    (0.975, "A/A"),
    (50.0, "mV/V"),
];

/// Each row of `TABLE`, tab-separated: the value, exactly; its unit as the
/// reader reads it; its four significant digits (`display::significant`), and
/// with a true minus (`display::number`); and its figure in engineering
/// units as the page writes it (`display::engineering`, `display::text`).
fn table() -> String {
    let mut out = String::new();
    for &(value, unit) in TABLE {
        let digits = display::significant(value);
        let figure = display::engineering(value, unit);
        let _ = writeln!(
            out,
            "{value:?}\t{}\t{digits}\t{}\t{}",
            display::unit(unit),
            display::number(&digits),
            display::text(&figure)
        );
    }
    out
}

fn main() -> ExitCode {
    let Some(output) = std::env::args()
        .skip(1)
        .find_map(|a| a.strip_prefix("--output=").map(str::to_owned))
    else {
        eprintln!("display_table: --output is required");
        return ExitCode::FAILURE;
    };
    if let Err(error) = std::fs::write(&output, table()) {
        eprintln!("display_table: {output}: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
