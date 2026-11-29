// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `matching_rules`'s rules, the level that a group meets and a
//! group's name, for matching_rules_test.py, which holds them to
//! matching_rules.py's, the copy that the check's program keeps until it is
//! Rust, so that an edit of either fails there. A test's program alone,
//! which no action runs.
//!
//!     matching_rules_probe rules           each rule and its lowest level,
//!                                          apart by a tab
//!     matching_rules_probe meets           each line of stdin a level, the
//!                                          rules passed or not (`rule=1`,
//!                                          `rule=0`) and those unmeasured,
//!                                          apart by tabs, a field's items
//!                                          by "|"; each line of stdout the
//!                                          level met
//!     matching_rules_probe names           each line of stdin a name's UTF-8
//!                                          bytes in hex; each line of stdout
//!                                          the hex of its normal name's UTF-8
//!                                          bytes

use std::io::{self, BufRead, BufWriter, Write};
use std::process::ExitCode;

fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if !text.is_ascii()
        || !text.len().is_multiple_of(2)
        || !text.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(format!("invalid hex: {text:?}"));
    }
    text.as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let digits = std::str::from_utf8(pair).map_err(|_| format!("invalid hex: {text:?}"))?;
            u8::from_str_radix(digits, 16).map_err(|_| format!("invalid hex: {text:?}"))
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A field's items, apart by "|"; none of an empty field.
fn items(field: &str) -> Vec<&str> {
    field.split('|').filter(|item| !item.is_empty()).collect()
}

fn run() -> Result<(), String> {
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("rules") => {
            for (rule, level) in matching_rules::RULES {
                writeln!(out, "{rule}\t{}", matching_rules::LEVELS[level])
                    .map_err(|error| format!("stdout: {error}"))?;
            }
        }
        Some("meets") => {
            for line in io::stdin().lock().lines() {
                let line = line.map_err(|error| format!("stdin: {error}"))?;
                let fields: Vec<&str> = line.split('\t').collect();
                let [level, passed, unmeasured] = fields[..] else {
                    return Err(format!(
                        "expected level, passed and unmeasured separated by tabs: {line:?}"
                    ));
                };
                let passed: Vec<(&str, bool)> = items(passed)
                    .into_iter()
                    .map(|item| {
                        let (rule, pass) = item
                            .rsplit_once('=')
                            .ok_or_else(|| format!("expected rule=1 or rule=0: {item:?}"))?;
                        Ok((rule, pass == "1"))
                    })
                    .collect::<Result<_, String>>()?;
                let met = matching_rules::meets(&passed, level, &items(unmeasured));
                writeln!(out, "{met}").map_err(|error| format!("stdout: {error}"))?;
            }
        }
        Some("names") => {
            for line in io::stdin().lock().lines() {
                let line = line.map_err(|error| format!("stdin: {error}"))?;
                let bytes = unhex(&line)?;
                let text = String::from_utf8(bytes)
                    .map_err(|error| format!("invalid UTF-8 for {line:?}: {error}"))?;
                let normal = matching_rules::normal_name(&text);
                writeln!(out, "{}", hex(normal.as_bytes()))
                    .map_err(|error| format!("stdout: {error}"))?;
            }
        }
        _ => return Err("usage: matching_rules_probe <rules|meets|names>".into()),
    }
    out.flush().map_err(|error| format!("stdout: {error}"))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("matching_rules_probe: {error}");
            ExitCode::FAILURE
        }
    }
}
