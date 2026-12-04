// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An extracted netlist's marks as the extraction writes them, by the card
//! writer's writers (ledare/circuit/extraction_cards.rs's `marks`), which the
//! toolbox's extraction program writes its message's fields by, of the fields
//! that it is given, for the test that holds extracted_marks.py's readers to
//! read them back (ledare/layout/extracted_marks_rust_test.py):
//!
//!     marks_lines --sha=<hex> [--unnamed=<words>] [--device=<name>,<x>,<y>]...
//!         [--estimated=<estimated>,<total>,<ohms>]
//!         [--own-fill=<squares>,<stated>]
//!
//! It prints the netlist's head, the marks in the order that the card writer
//! writes them (its `marks::lines`), then a subcircuit of no device.

use std::process::ExitCode;

use extraction_cards::marks;

fn run(arguments: &[String]) -> Result<String, String> {
    let mut sha = None;
    let (mut unnamed, mut points, mut estimated, mut own) =
        (String::new(), String::new(), String::new(), String::new());
    for argument in arguments {
        let (name, value) = (argument.strip_prefix("--"))
            .and_then(|rest| rest.split_once('='))
            .ok_or_else(|| format!("not an option: {argument}"))?;
        let fields: Vec<&str> = value.split(',').collect();
        let number = |k: usize| -> Result<u64, String> {
            fields
                .get(k)
                .and_then(|w| w.parse().ok())
                .ok_or_else(|| format!("{argument}: field {k} isn't a whole number"))
        };
        match name {
            "sha" => sha = Some(value.to_string()),
            "unnamed" => unnamed = marks::unnamed_lines(value),
            "device" => {
                let [device, x, y] = fields[..] else {
                    return Err(format!("{argument}: not <name>,<x>,<y>"));
                };
                let whole = |w: &str| w.parse::<i64>().map_err(|e| format!("{argument}: {e}"));
                points.push_str(&marks::device_line(device, whole(x)?, whole(y)?));
            }
            "estimated" => {
                let ohms: f64 = (fields.get(2).and_then(|w| w.parse().ok()))
                    .ok_or_else(|| format!("{argument}: no ohms"))?;
                estimated = marks::estimated_squares_line(number(0)?, number(1)?, ohms);
            }
            "own-fill" => {
                if fields.len() != 2 {
                    return Err(format!("{argument}: not <squares>,<stated>"));
                }
                own = marks::own_fill_line(number(0)?, number(1)?);
            }
            _ => return Err(format!("unrecognized option: {argument}")),
        }
    }
    let sha = sha.ok_or("the following argument is required: --sha")?;
    Ok(format!(
        "{}{unnamed}{points}{estimated}{own}.subckt top\n.ends\n",
        marks::extracted_from_line(&sha)
    ))
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(words) => {
            eprintln!("{words}");
            ExitCode::FAILURE
        }
    }
}
