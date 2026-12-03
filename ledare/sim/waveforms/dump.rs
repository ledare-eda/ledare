// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Prints what `waveforms_read` reads of a plot's Arrow file, for
//! waveforms_test.py to hold to the tests' own reading of ngspice's raw file
//! (raw_testing.py):
//!
//! ```text
//! waveforms_dump <file.arrow>
//! plot <name>
//! complex <true|false>
//! points <points>
//! vector <position> <kind> <name>
//! <point> <real bits> <imaginary bits>
//! first <position> <name>
//! last <position> <name>
//! ```
//!
//! a vector's lines in its order, each value as the 16 hexadecimal digits of
//! its bits, a real plot's imaginary parts 0; then, for each name that the
//! plot holds, the positions of its first and last vectors. It fails where a
//! value isn't borrowed from the file's map, or a vector's values read as
//! slices differ from their copy.
//!
//! It reads its argument into a private copy first, a file that it creates
//! and unlinks at once, so that nothing else can name it, and maps that: so
//! that the mapped reader's contract holds whatever its argument is, as a
//! file that another process rewrites, or a pipe, which can't be mapped.

use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use waveforms_read::{Series, Values, Waveforms};

/// A series' values, checked to be borrowed from the file's map, and as
/// its copy holds them.
fn values(file: &Waveforms, series: &Series) -> Result<Vec<f64>, String> {
    if !file.borrows(series) {
        return Err("a series was copied out of the file's map".to_string());
    }
    let slices: Vec<f64> = series.slices().flatten().copied().collect();
    let copied = series.to_vec();
    let bits = |values: &[f64]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    if bits(&slices) != bits(&copied) || slices.len() != series.len() {
        return Err("a series' slices differ from its copy".to_string());
    }
    Ok(copied)
}

/// A private copy of the file at `path`: created anew in the temporary
/// directory, its name unlinked once it is open, and `path`'s bytes copied
/// into it.
fn private_copy(path: &str) -> Result<File, String> {
    let directory = std::env::var_os("TMPDIR").map_or_else(std::env::temp_dir, Into::into);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let name = directory.join(format!("waveforms_dump.{}.{nanos}", std::process::id()));
    let mut copy = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&name)
        .map_err(|error| format!("{}: {error}", name.display()))?;
    std::fs::remove_file(&name).map_err(|error| format!("{}: {error}", name.display()))?;
    let mut source = File::open(path).map_err(|error| format!("{path}: {error}"))?;
    std::io::copy(&mut source, &mut copy).map_err(|error| format!("{path}: {error}"))?;
    Ok(copy)
}

/// What the reader reads of the file at `path`.
fn dumped(path: &str) -> Result<String, String> {
    let copy = private_copy(path)?;
    // SAFETY: the copy is a file that this process created and unlinked,
    // which no other process can name, and that nothing in this process
    // writes once it is copied, from the call to open_file until it and
    // everything read through it are gone.
    let file =
        unsafe { Waveforms::open_file(&copy) }.map_err(|error| format!("{path}: {error}"))?;
    let mut out = String::new();
    let _ = writeln!(out, "plot {}", file.plot());
    let _ = writeln!(out, "complex {}", file.complex());
    let _ = writeln!(out, "points {}", file.points());
    for (position, vector) in file.vectors().iter().enumerate() {
        let _ = writeln!(out, "vector {position} {} {}", vector.kind, vector.name);
        if file.find(vector).is_none_or(|found| found > position) {
            return Err(format!(
                "{path}: vector {position} isn't found by its metadata"
            ));
        }
        let (real, imaginary) = match file.vector(position).map_err(|e| e.to_string())? {
            Values::Real(series) => {
                let real = values(&file, &series)?;
                let zeros = vec![0.0; real.len()];
                (real, zeros)
            }
            Values::Complex { real, imaginary } => {
                (values(&file, &real)?, values(&file, &imaginary)?)
            }
        };
        if real.len() != file.points() || imaginary.len() != file.points() {
            return Err(format!(
                "{path}: vector {position} isn't the plot's points long"
            ));
        }
        for (point, (re, im)) in real.iter().zip(&imaginary).enumerate() {
            let _ = writeln!(out, "{point} {:016x} {:016x}", re.to_bits(), im.to_bits());
        }
    }
    let mut seen: Vec<&str> = Vec::new();
    for vector in file.vectors() {
        if seen.contains(&vector.name.as_str()) {
            continue;
        }
        seen.push(&vector.name);
        let (Some(first), Some(last)) = (file.first(&vector.name), file.last(&vector.name)) else {
            return Err(format!("{path}: {:?} isn't found by its name", vector.name));
        };
        let _ = writeln!(out, "first {first} {}", vector.name);
        let _ = writeln!(out, "last {last} {}", vector.name);
    }
    Ok(out)
}

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: waveforms_dump <file.arrow>");
        return ExitCode::FAILURE;
    };
    match dumped(&path) {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
