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
//! `write_points`, which reads the plot's values in ngspice's layout. Its
//! header is read with `raw_plot`; the kernel's own header checks are its
//! own.

use std::fs::File;
use std::process::ExitCode;

use raw_plot::layouts;
use waveforms_write::{Plot, Vector, write_points};

/// Writes every plot of the raw file at `raw` to `<prefix><n>.arrow`.
fn run(raw: &str, prefix: &str) -> Result<(), String> {
    let data = std::fs::read(raw).map_err(|error| format!("{raw}: {error}"))?;
    let found = layouts(&data).map_err(|error| format!("{raw}: {error}"))?;
    for (index, layout) in found.iter().enumerate() {
        let plot = Plot {
            name: layout.name.clone(),
            complex: layout.complex,
            vectors: layout
                .variables
                .iter()
                .map(|variable| Vector {
                    name: variable.name.clone(),
                    kind: variable.kind.clone(),
                })
                .collect(),
        };
        let path = format!("{prefix}{index}.arrow");
        let file = File::create(&path).map_err(|error| format!("{path}: {error}"))?;
        let values = &data[layout.start..layout.start + layout.length];
        write_points(&plot, layout.points, values, file)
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
