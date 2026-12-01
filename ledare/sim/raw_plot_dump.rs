// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Prints each value of a binary raw file's plots, for raw_plot_test.py to
//! hold to the tests' own reading (raw_testing.py):
//!
//! ```text
//! raw_plot_dump <file.raw>
//! plot <name>
//! <variable> <point> <real> <imaginary>
//! ```
//!
//! each number as Rust writes an f64, the shortest text that reads back as
//! it; a real plot's imaginary parts 0.

use std::process::ExitCode;

use raw_plot::{Vector, read};

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: raw_plot_dump <file.raw>");
        return ExitCode::FAILURE;
    };
    let data = match std::fs::read(&path) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("{path}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let plots = match read(&data) {
        Ok(plots) => plots,
        Err(error) => {
            eprintln!("{path}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut out = String::new();
    for plot in &plots {
        out.push_str(&format!("plot {}\n", plot.name));
        for (index, variable) in plot.variables.iter().enumerate() {
            let values: Vec<(f64, f64)> = match plot.vector(index) {
                Vector::Real(values) => values.into_iter().map(|v| (v, 0.0)).collect(),
                Vector::Complex(values) => values,
            };
            for (point, (re, im)) in values.into_iter().enumerate() {
                out.push_str(&format!("{} {point} {re:?} {im:?}\n", variable.name));
            }
        }
    }
    print!("{out}");
    ExitCode::SUCCESS
}
