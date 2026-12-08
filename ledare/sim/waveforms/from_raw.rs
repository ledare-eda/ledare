// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes each plot of an ngspice binary raw file as an Arrow file, for
//! waveforms_test.py to hold to the tests' own reading (raw_testing.py):
//!
//! ```text
//! waveforms_from_raw <file.raw> <prefix>
//! ```
//!
//! writes `<prefix><n>.arrow` for the file's plot `n`, from 0, through
//! `write_points`, which reads the plot's values in ngspice's layout from
//! the file itself. Its headers are read with `raw_plot`, and each plot's
//! values found after its header's line `Binary:`; the kernel's own header
//! checks are its own.

use std::fs::File;
use std::process::ExitCode;

use raw_plot::read;
use waveforms_write::{Plot, Vector, write_points};

/// The line that ends a plot's header, before its values.
const BINARY: &[u8] = b"Binary:\n";

/// Writes every plot of the raw file at `raw` to `<prefix><n>.arrow`.
fn run(raw: &str, prefix: &str) -> Result<(), String> {
    let data = std::fs::read(raw).map_err(|error| format!("{raw}: {error}"))?;
    let plots = read(&data).map_err(|error| format!("{raw}: {error}"))?;
    let mut offset = 0;
    for (index, found) in plots.iter().enumerate() {
        let plot = Plot {
            name: found.name.clone(),
            complex: found.complex,
            vectors: found
                .variables
                .iter()
                .map(|variable| Vector {
                    name: variable.name.clone(),
                    kind: variable.kind.clone(),
                    // A raw file states no unit, and this tool holds the
                    // format's layout and values, not Ledare's names.
                    unit: String::new(),
                })
                .collect(),
        };
        let start = data[offset..]
            .windows(BINARY.len())
            .position(|window| window == BINARY)
            .map(|at| offset + at + BINARY.len())
            .ok_or_else(|| format!("{raw}: plot {index} has no line Binary:"))?;
        let length = found.points * plot.width() * 8;
        let values = data
            .get(start..start + length)
            .ok_or_else(|| format!("{raw}: plot {index}'s values end past the file"))?;
        offset = start + length;
        let path = format!("{prefix}{index}.arrow");
        let file = File::create(&path).map_err(|error| format!("{path}: {error}"))?;
        write_points(&plot, found.points, values, file)
            .map_err(|error| format!("{path}: {error}"))?
            .sync_all()
            .map_err(|error| format!("{path}: {error}"))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, raw, prefix] = args.as_slice() else {
        eprintln!("usage: waveforms_from_raw <file.raw> <prefix>");
        return ExitCode::FAILURE;
    };
    match run(raw, prefix) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
