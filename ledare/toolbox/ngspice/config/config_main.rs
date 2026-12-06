// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes the ngspice simulator's compiled configuration, filled from the
//! PDK's cards' facts (`ngspice_config::filled`), the build action of
//! `ngspice_config` (ledare/toolbox/ngspice/config/config.bzl):
//!
//! ```text
//! ngspice_config --simulation=<simulation.binpb> --spice-card-format=<spice_card_format.binpb>
//!     --out=<simulation.binpb>
//! ```

use std::fs;
use std::process::ExitCode;

use buffa::Message;
use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use simulation_rust_proto::ledare::Simulation;

const USAGE: &str = "usage: ngspice_config --simulation=<simulation.binpb> \
                     --spice-card-format=<spice_card_format.binpb> --out=<simulation.binpb>";

/// The configuration's, the cards' facts' and the output's paths of `args`.
fn parse_args(args: &[String]) -> Result<(String, String, String), String> {
    let mut simulation: Option<String> = None;
    let mut cards: Option<String> = None;
    let mut out: Option<String> = None;
    for arg in args {
        let (slot, value) = if let Some(value) = arg.strip_prefix("--simulation=") {
            (&mut simulation, value)
        } else if let Some(value) = arg.strip_prefix("--spice-card-format=") {
            (&mut cards, value)
        } else if let Some(value) = arg.strip_prefix("--out=") {
            (&mut out, value)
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
    match (simulation, cards, out) {
        (Some(simulation), Some(cards), Some(out)) => Ok((simulation, cards, out)),
        _ => Err(format!(
            "missing --simulation, --spice-card-format or --out\n{USAGE}"
        )),
    }
}

/// The message of the file at `path`, `what`.
fn read<M: Message + Default>(path: &str, what: &str) -> Result<M, String> {
    let bytes = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    build_decode::decode(&bytes).map_err(|error| format!("{path} isn't a {what}: {error}"))
}

/// Reads the configuration and the cards' facts and writes the filled
/// configuration.
fn run(args: &[String]) -> Result<(), String> {
    let (simulation, cards, out) = parse_args(args)?;
    let given: Simulation = read(&simulation, "ledare.Simulation")?;
    let facts: CardFormat = read(&cards, "ledare.toolbox.spice.CardFormat")?;
    let found =
        ngspice_config::filled(given, &facts).map_err(|words| format!("{simulation}: {words}"))?;
    fs::write(&out, found.encode_to_vec()).map_err(|error| format!("{out}: {error}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(words) => {
            eprintln!("ngspice_config: {words}");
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
    fn each_file_is_named() {
        assert_eq!(
            parse_args(&args(&[
                "--out=o",
                "--spice-card-format=c",
                "--simulation=s"
            ])),
            Ok(("s".to_string(), "c".to_string(), "o".to_string()))
        );
    }

    #[test]
    fn a_missing_empty_repeated_or_unknown_argument_is_refused() {
        for given in [
            vec!["--simulation=s", "--spice-card-format=c"],
            vec!["--simulation=", "--spice-card-format=c", "--out=o"],
            vec![
                "--simulation=s",
                "--simulation=t",
                "--spice-card-format=c",
                "--out=o",
            ],
            vec![
                "--simulation=s",
                "--spice-card-format=c",
                "--out=o",
                "--descriptor=d",
            ],
        ] {
            assert!(parse_args(&args(&given)).is_err(), "{given:?}");
        }
    }
}
