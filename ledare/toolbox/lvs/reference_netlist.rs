// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes the reference netlist that LVS compares a layout with: every module
//! of a drawn circuit as a subcircuit (`sim_compile::spice_writer::subcircuits`,
//! the deck compiler's writer of SPICE), the circuit as the layout's drawing
//! step wrote it, its cells' dummies and turned capacitors among its devices
//! (ledare/layout/dummies.py's `drawn`). The first action of `layout_lvs`
//! (ledare/layout/layout.bzl), so that one writer of SPICE writes it, whichever
//! program drew the layout; a test's or a tool's process writes it by the same
//! function (`ledare.toolbox.ngspice.compile._subcircuits`,
//! ledare/layout/reference_netlist.py's `netlist`).
//!
//! Usage:
//!
//!     reference_netlist --circuit=<drawn.binpb> --pdk-descriptor=<pdk.binpb>
//!         --spice-card-format=<spice_card_format.binpb> --spice=<out.spice>
//!
//! The arguments are the four flags that layout.bzl's `_reference_netlist`
//! passes, each exactly once, by its whole name, its value after `=` or as
//! the next argument: `--circuit`, the drawn circuit's `ledare.Package`;
//! `--pdk-descriptor`, the PDK's `ledare.Pdk`; `--spice-card-format`, its cards'
//! facts, a `ledare.toolbox.spice.CardFormat`, by which the netlists write
//! the PDK's cells (the deck compiler's writer takes them as a configuration
//! of them alone, `ngspice_config::of_cards`); and `--spice`, the netlist
//! that it writes. No abbreviation of a flag is taken, as Python's argparse
//! took one. `-h` or `--help` prints the usage and exits 0. A wrong
//! argument, or a refusal of the circuit, as a module that can't be
//! manufactured or a device that circuit validation
//! (ledare/circuit/validate.py) rules out, is its words on stderr and
//! status 1.

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use buffa::Message;
use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use circuit_rust_proto::ledare::Package;
use lexopt::Arg;
use pdk_rust_proto::ledare::Pdk;
use sim_compile::process::Process;

const USAGE: &str = "\
usage: reference_netlist --circuit=<drawn.binpb> --pdk-descriptor=<pdk.binpb> \
--spice-card-format=<spice_card_format.binpb> --spice=<out.spice>";

/// What `-h` and `--help` print.
const HELP: &str = "\
usage: reference_netlist --circuit=<drawn.binpb> --pdk-descriptor=<pdk.binpb> \
--spice-card-format=<spice_card_format.binpb> --spice=<out.spice>

Writes the reference netlist that LVS compares a layout with: every module
of the drawn circuit as a subcircuit, by the deck compiler's writer of SPICE.

  --circuit=<path>         the drawn circuit, a ledare.Package
  --pdk-descriptor=<path>  the PDK's descriptor, a ledare.Pdk
  --spice-card-format=<path>     its cards' facts, a ledare.toolbox.spice.CardFormat
  --spice=<path>           the netlist to write
  -h, --help               print this and exit
";

/// What the arguments ask for: the netlist written, or the help.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Written(Args),
    Help,
}

#[derive(Debug, PartialEq, Eq)]
struct Args {
    circuit: PathBuf,
    pdk_descriptor: PathBuf,
    spice_card_format: PathBuf,
    spice: PathBuf,
}

fn parsed(argv: &[OsString]) -> Result<Asked, String> {
    let mut parser = lexopt::Parser::from_args(argv);
    let mut circuit: Option<PathBuf> = None;
    let mut pdk_descriptor: Option<PathBuf> = None;
    let mut spice_card_format: Option<PathBuf> = None;
    let mut spice: Option<PathBuf> = None;
    while let Some(arg) = parser.next().map_err(|e| format!("{e}\n{USAGE}"))? {
        let slot = match arg {
            Arg::Short('h') | Arg::Long("help") => return Ok(Asked::Help),
            Arg::Long("circuit") => &mut circuit,
            Arg::Long("pdk-descriptor") => &mut pdk_descriptor,
            Arg::Long("spice-card-format") => &mut spice_card_format,
            Arg::Long("spice") => &mut spice,
            other => return Err(format!("{}\n{USAGE}", other.unexpected())),
        };
        if slot.is_some() {
            return Err(format!("an option is given twice\n{USAGE}"));
        }
        let value = parser.value().map_err(|e| format!("{e}\n{USAGE}"))?;
        *slot = Some(PathBuf::from(value));
    }
    match (circuit, pdk_descriptor, spice_card_format, spice) {
        (Some(circuit), Some(pdk_descriptor), Some(spice_card_format), Some(spice)) => {
            Ok(Asked::Written(Args {
                circuit,
                pdk_descriptor,
                spice_card_format,
                spice,
            }))
        }
        _ => Err(format!(
            "--circuit, --pdk-descriptor, --spice-card-format and --spice are required\n{USAGE}"
        )),
    }
}

/// The message in the file `path`, to no limit of buffa's (`build_decode`).
fn decoded<M: Message>(path: &PathBuf, what: &str) -> Result<M, String> {
    let bytes = fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    build_decode::decode(&bytes)
        .map_err(|e| format!("{what} {} doesn't decode: {e}", path.display()))
}

fn run(argv: &[OsString]) -> Result<(), String> {
    let args = match parsed(argv)? {
        Asked::Written(args) => args,
        Asked::Help => {
            print!("{HELP}");
            return Ok(());
        }
    };
    let package: Package = decoded(&args.circuit, "the circuit")?;
    let pdk: Pdk = decoded(&args.pdk_descriptor, "the PDK's descriptor")?;
    let cards: CardFormat = decoded(&args.spice_card_format, "the PDK's cards' facts")?;
    let process = Process::new(pdk, ngspice_config::of_cards(&cards));
    let text = sim_compile::spice_writer::subcircuits(&package, &process, None)?;
    fs::write(&args.spice, text).map_err(|e| format!("can't write {}: {e}", args.spice.display()))
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&argv) {
        Ok(()) => ExitCode::SUCCESS,
        Err(words) => {
            eprintln!("{words}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn each_flag_is_read_once_by_its_whole_name() {
        assert_eq!(
            parsed(&args(&[
                "--circuit=c.binpb",
                "--pdk-descriptor",
                "p.binpb",
                "--spice-card-format=s.binpb",
                "--spice=o.spice"
            ])),
            Ok(Asked::Written(Args {
                circuit: PathBuf::from("c.binpb"),
                pdk_descriptor: PathBuf::from("p.binpb"),
                spice_card_format: PathBuf::from("s.binpb"),
                spice: PathBuf::from("o.spice"),
            }))
        );
        for help in ["-h", "--help"] {
            assert_eq!(parsed(&args(&[help])), Ok(Asked::Help), "{help}");
            assert_eq!(
                parsed(&args(&["--circuit=c", help])),
                Ok(Asked::Help),
                "{help}"
            );
        }
        assert_eq!(
            parsed(&args(&["--circuit=c", "--pdk-descriptor=p"])),
            Err(format!(
                "--circuit, --pdk-descriptor, --spice-card-format and --spice are required\n{USAGE}"
            ))
        );
        assert_eq!(
            parsed(&args(&[
                "--circuit=c",
                "--circuit=d",
                "--pdk-descriptor=p",
                "--spice=o"
            ])),
            Err(format!("an option is given twice\n{USAGE}"))
        );
        assert_eq!(
            parsed(&args(&["--circ=c"])),
            Err(format!("invalid option '--circ'\n{USAGE}"))
        );
        assert_eq!(
            parsed(&args(&["c.binpb"])),
            Err(format!("unexpected argument \"c.binpb\"\n{USAGE}"))
        );
    }
}
