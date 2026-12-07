// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes what Ledare's planning reads of the ngspice simulator, its
//! `ledare.SimulatorFacts`, of its configuration (`facts`), the build action
//! of `ngspice_simulator` (ledare/toolbox/ngspice/defs.bzl):
//!
//! ```text
//! simulator_facts --simulation=<simulation.binpb> --facts=<facts.binpb>
//! ```

use std::fs;
use std::process::ExitCode;

use buffa::Message;
use simulation_rust_proto::ledare::toolbox::ngspice::Simulation;

const USAGE: &str = "usage: simulator_facts --simulation=<simulation.binpb> --facts=<facts.binpb>";

/// The configuration's path and the facts' path of `args`.
fn parse_args(args: &[String]) -> Result<(String, String), String> {
    let mut simulation: Option<String> = None;
    let mut facts: Option<String> = None;
    for arg in args {
        let (slot, value) = if let Some(value) = arg.strip_prefix("--simulation=") {
            (&mut simulation, value)
        } else if let Some(value) = arg.strip_prefix("--facts=") {
            (&mut facts, value)
        } else {
            return Err(format!("unexpected argument {arg}\n{USAGE}"));
        };
        if value.is_empty() {
            return Err(format!("{arg} names no file\n{USAGE}"));
        }
        if slot.replace(value.to_string()).is_some() {
            return Err(format!("{arg} given twice\n{USAGE}"));
        }
    }
    match (simulation, facts) {
        (Some(simulation), Some(facts)) => Ok((simulation, facts)),
        _ => Err(format!("missing --simulation or --facts\n{USAGE}")),
    }
}

/// Reads the configuration and writes its facts.
fn run(args: &[String]) -> Result<(), String> {
    let (simulation, facts) = parse_args(args)?;
    let bytes = fs::read(&simulation).map_err(|error| format!("{simulation}: {error}"))?;
    let read: Simulation = build_decode::decode(&bytes).map_err(|error| {
        format!("{simulation} isn't a ledare.toolbox.ngspice.Simulation: {error}")
    })?;
    let found = simulator_facts::facts(&read).map_err(|words| format!("{simulation}: {words}"))?;
    fs::write(&facts, found.encode_to_vec()).map_err(|error| format!("{facts}: {error}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(words) => {
            eprintln!("simulator_facts: {words}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_args;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_string()).collect()
    }

    #[test]
    fn both_files_are_named() {
        assert_eq!(
            parse_args(&args(&["--facts=f", "--simulation=s"])),
            Ok(("s".to_string(), "f".to_string()))
        );
    }

    #[test]
    fn a_missing_empty_repeated_or_unknown_argument_is_refused() {
        for given in [
            vec!["--simulation=s"],
            vec!["--facts=f"],
            vec!["--simulation=", "--facts=f"],
            vec!["--simulation=s", "--simulation=t", "--facts=f"],
            vec!["--simulation=s", "--facts=f", "--descriptor=d"],
        ] {
            assert!(parse_args(&args(&given)).is_err(), "{given:?}");
        }
    }
}
