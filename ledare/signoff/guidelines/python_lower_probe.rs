// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate's lower case of a str (`python_lower`) and its tables of
//! Python's Unicode (`casing`), for python_lower_test.py, which holds them to
//! the interpreter's `str.lower` of every code point, so that an upgrade of
//! Rust's Unicode or of Python's that moves one fails there. A test's
//! program alone, which no action runs.
//!
//!     python_lower_probe          each line of stdin a str's code points,
//!                                 in hex, apart by spaces; each line of
//!                                 stdout its lower case's, alike
//!     python_lower_probe casing   the case-ignorable characters' ranges,
//!                                 `ignorable <first> <last>`, and the cased
//!                                 ones', `cased <first> <last>`, in hex

use std::io::{self, BufRead, BufWriter, Write};
use std::process::ExitCode;

fn parse_line(line: &str) -> Result<String, String> {
    line.split_whitespace()
        .map(|word| {
            if !word.is_ascii() || !word.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(format!("invalid code point in hex: {word:?}"));
            }
            let point = u32::from_str_radix(word, 16)
                .map_err(|_| format!("invalid code point in hex: {word:?}"))?;
            char::from_u32(point).ok_or_else(|| format!("not a Unicode scalar value: 0x{point:x}"))
        })
        .collect()
}

fn run() -> Result<(), String> {
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    match std::env::args().nth(1).as_deref() {
        Some("casing") => {
            let (ignorable, cased) = guidelines::casing();
            for (name, ranges) in [("ignorable", ignorable), ("cased", cased)] {
                for (first, last) in ranges {
                    writeln!(out, "{name} {first:x} {last:x}")
                        .map_err(|error| format!("stdout: {error}"))?;
                }
            }
            return out.flush().map_err(|error| format!("stdout: {error}"));
        }
        None => {}
        Some(other) => return Err(format!("unknown mode: {other:?}")),
    }
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|error| format!("stdin: {error}"))?;
        let text = parse_line(&line)?;
        let lowered = guidelines::python_lower(&text);
        let words: Vec<String> = lowered
            .chars()
            .map(|c| format!("{:x}", u32::from(c)))
            .collect();
        writeln!(out, "{}", words.join(" ")).map_err(|error| format!("stdout: {error}"))?;
    }
    out.flush().map_err(|error| format!("stdout: {error}"))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("python_lower_probe: {error}");
            ExitCode::FAILURE
        }
    }
}
