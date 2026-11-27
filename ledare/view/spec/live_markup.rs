//! Writes the view's component markup (`bench_view::live::live`) to
//! `--output=`, and its shadow root's style (`bench_view::html::shadow_style`)
//! to `--style=`, which the script's tests put in the views that they write
//! by hand (testing.mjs); and to `--display=` the Rust's writing of each
//! figure of `TABLE`, which the script's own is held to (format_test.mjs).

use std::fmt::Write as _;
use std::process::ExitCode;

use bench_view::{display, fill};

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
];

/// Each row of `TABLE`, tab-separated: the value, exactly; its unit as the
/// reader reads it; its four significant digits (`fill::significant`), and
/// with a true minus (`display::number`); and its figure in engineering
/// units as the page writes it (`fill::figure`, `display::text`).
fn table() -> String {
    let mut out = String::new();
    for &(value, unit) in TABLE {
        let digits = fill::significant(value);
        let figure = fill::figure(&quantity::evaluator::Value::new(value, unit)).text;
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
    let flag = |name: &str| {
        std::env::args()
            .skip(1)
            .find_map(|a| a.strip_prefix(name).map(str::to_owned))
    };
    let (Some(output), Some(style), Some(numbers)) =
        (flag("--output="), flag("--style="), flag("--display="))
    else {
        eprintln!("live_markup: --output, --style and --display are required");
        return ExitCode::FAILURE;
    };
    for (path, text) in [
        (&output, bench_view::live::live().into_string()),
        (&style, bench_view::html::shadow_style()),
        (&numbers, table()),
    ] {
        if let Err(error) = std::fs::write(path, text) {
            eprintln!("live_markup: {path}: {error}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
