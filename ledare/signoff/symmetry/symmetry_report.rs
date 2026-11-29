//! The symmetry check's program, of a block's
//! `:<block>_<pdk>_symmetry_report` action (ledare/ledare.bzl), which
//! check.py's `symmetry-report` was (proposals/layout_in_rust.md, step 16h):
//!
//!     symmetry_report report --circuit=<path> --pdk=gf180mcuD
//!         --descriptor=<path> --readings=<path> --report=<path>
//!
//! It reads the PDK's descriptor, which its action gives, so that the
//! program, which every block's action of every PDK runs, carries none;
//! the circuit that the block's layout action drew; and the check's
//! readings (symmetry_readings.proto), the extracted netlist's cards among
//! them, so that it carries no SPICE parser; and writes the report that
//! the crate `signoff_symmetry` assembles (`report`), binary, whether or
//! not the layout passes, as check.py wrote it. What it fails with it
//! writes to stderr, `<class>: <words>`, the class by its traceback's name,
//! or the class alone where the words are empty, and exits 1, for
//! ledare/signoff/programs.py to raise again; a command line that it
//! doesn't read, its usage, exiting 2.
//!
//!     symmetry_report report ... --calibration=<path> --asked=<path>
//!
//! (of readings built in process, symmetry_program.py's): the calibration
//! is asked, request by request, its answers so far in `--calibration`, a
//! CalibrationAsked (calibration_asked.proto), each occurrence of a request
//! apart, in the order that the comparison asks them. At the first request
//! past them the comparison stops, and the program writes that request to
//! `--asked` and exits 3, for its caller to answer it and run it again. So
//! each request is asked where check.py's comparison asked it in process,
//! in its order, and no other: no simulation of the calibration starts
//! before the comparison asks for it. An answer that answers no request,
//! and one that the comparison doesn't take, are refused (RuntimeError).
//!
//!     symmetry_report report ... --calibration=<path> --asked=<path> --plan
//!
//! (the symmetry planner's, calibration.py's `plan`): the matched groups'
//! comparison alone, its calibration asked so, and a report of the groups
//! and nothing else (the crate's `report::planned`), so that the planner
//! asks what the groups' comparison asks and refuses what it refuses, as
//! when the planner compared them in Python, and the symmetry intents' and
//! the pairs' refusals are the report's.

use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

use std::rc::Rc;

use buffa::Message;
use calibration_asked_rust_proto::ledare::CalibrationAsked;
use calibration_asked_rust_proto::ledare::calibration_asked::{Request, request};
use circuit_rust_proto::ledare::Package;
use python_format::repr;
use signoff_pool_program::{Arguments, DEFERRED, descriptor, failed, message, write};
use signoff_symmetry::calibration::{Asked, Asking, InProcess, PassiveUnit};
use symmetry_readings_rust_proto::ledare::SymmetryReadings;
use symmetry_readings_rust_proto::ledare::symmetry_readings::{Sigma, Unit};

const USAGE: &str = "usage: symmetry_report report --circuit CIRCUIT --pdk PDK --descriptor \
                     DESCRIPTOR --readings READINGS --report REPORT [--calibration CALIBRATION \
                     --asked ASKED [--plan]]";

/// The command line's files and the PDK's name; and, of readings built in
/// process, the calibration's answers so far, where its next requests go,
/// and whether the planner asks them (`--plan`).
#[derive(Debug, Default, PartialEq)]
struct Given {
    circuit: PathBuf,
    pdk: String,
    descriptor: PathBuf,
    readings: PathBuf,
    report: PathBuf,
    calibration: Option<PathBuf>,
    asked: Option<PathBuf>,
    plan: bool,
}

/// Whether `value`, the token after an option, is an option itself, as
/// argparse takes it: one that begins with "-", but "-" alone and a
/// negative number.
fn optional(value: &[u8]) -> bool {
    let negative = value.len() > 1
        && value[1..].iter().all(|b| b.is_ascii_digit() || *b == b'.')
        && value[1..].iter().filter(|b| **b == b'.').count() <= 1
        && value[1..].iter().any(u8::is_ascii_digit);
    value.first() == Some(&b'-') && value.len() > 1 && !negative
}

/// The `report` command's options of `argv`, each `--name=value` or
/// `--name value`, all required; a path any bytes, as argparse took them,
/// and the PDK's name words. Why not, in argparse's words.
fn arguments(argv: &[OsString]) -> Result<Given, String> {
    let mut given = argv.iter();
    match given.next().map(|a| a.to_str()) {
        Some(Some("report")) => {}
        Some(other) => {
            return Err(format!(
                "no command {}; the command is report",
                repr(other.unwrap_or("\u{fffd}"))
            ));
        }
        None => return Err("the command is report".to_string()),
    }
    let mut found = Given::default();
    let mut seen: Vec<&'static str> = Vec::new();
    while let Some(argument) = given.next() {
        let bytes = argument.as_bytes();
        // A flag, which takes no value, as argparse's `store_true`.
        if bytes == b"--plan" {
            found.plan = true;
            continue;
        }
        if let Some(value) = bytes.strip_prefix(b"--plan=") {
            return Err(format!(
                "argument --plan: ignored explicit argument {:?}",
                String::from_utf8_lossy(value)
            ));
        }
        let (name, value): (&[u8], OsString) = match bytes.iter().position(|&b| b == b'=') {
            Some(at) => (&bytes[..at], OsString::from_vec(bytes[at + 1..].to_vec())),
            None => {
                // An option's operand that is an option itself, which
                // argparse doesn't take as one.
                let value = given
                    .next()
                    .filter(|value| !optional(value.as_bytes()))
                    .ok_or_else(|| {
                        format!(
                            "argument {}: expected one argument",
                            String::from_utf8_lossy(bytes)
                        )
                    })?;
                (bytes, value.clone())
            }
        };
        let option: &'static str = match name {
            b"--circuit" => {
                found.circuit = PathBuf::from(value);
                "--circuit"
            }
            b"--pdk" => {
                found.pdk = value
                    .into_string()
                    .map_err(|_| "argument --pdk: not UTF-8".to_string())?;
                "--pdk"
            }
            b"--descriptor" => {
                found.descriptor = PathBuf::from(value);
                "--descriptor"
            }
            b"--readings" => {
                found.readings = PathBuf::from(value);
                "--readings"
            }
            b"--report" => {
                found.report = PathBuf::from(value);
                "--report"
            }
            b"--calibration" => {
                found.calibration = Some(PathBuf::from(value));
                "--calibration"
            }
            b"--asked" => {
                found.asked = Some(PathBuf::from(value));
                "--asked"
            }
            other => {
                return Err(format!(
                    "unrecognized argument: {}",
                    String::from_utf8_lossy(other)
                ));
            }
        };
        seen.push(option);
    }
    let missing: Vec<&str> = [
        "--circuit",
        "--pdk",
        "--descriptor",
        "--readings",
        "--report",
    ]
    .into_iter()
    .filter(|name| !seen.contains(name))
    .collect();
    if !missing.is_empty() {
        return Err(format!(
            "the following arguments are required: {}",
            missing.join(", ")
        ));
    }
    if found.calibration.is_some() != found.asked.is_some() {
        return Err("--calibration and --asked go together".to_string());
    }
    if found.plan && found.calibration.is_none() {
        return Err("--plan asks the calibration: it goes with --calibration".to_string());
    }
    Ok(found)
}

/// The answers of `asked`, as the comparison takes them; a RuntimeError's
/// line of one that answers no request.
fn answers(asked: &CalibrationAsked) -> Result<Vec<Asked>, String> {
    asked
        .requests
        .iter()
        .enumerate()
        .map(|(at, r)| match &r.request {
            Some(request::Request::Sigma(s)) => Ok(Asked::Sigma {
                unit: s.unit.clone(),
                amperes: s.amperes,
                sigma: s.sigma,
            }),
            Some(request::Request::Unit(u)) => Ok(Asked::Unit {
                device: u.device.clone(),
                unit: PassiveUnit {
                    spread: u.spread,
                    value: u.value,
                    resting: u.resting.clone(),
                },
            }),
            None => Err(failure(
                "RuntimeError",
                &format!("the calibration's answer {at} answers no request"),
            )),
        })
        .collect()
}

/// `requests` as the program writes them, its callers' to answer.
fn requests(requests: &[Asked], units: bool) -> CalibrationAsked {
    CalibrationAsked {
        units,
        requests: requests
            .iter()
            .map(|asked| Request {
                request: Some(match asked {
                    Asked::Sigma { unit, amperes, .. } => {
                        request::Request::Sigma(Box::new(Sigma {
                            unit: unit.clone(),
                            amperes: *amperes,
                            ..Default::default()
                        }))
                    }
                    Asked::Unit { device, .. } => request::Request::Unit(Box::new(Unit {
                        device: device.clone(),
                        ..Default::default()
                    })),
                }),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// The PDK's extracted cells, of its descriptor: the cell that Magic
/// extracts each capacitor class as, where it gives one, by the
/// schematic's cell (eda.py's `extracted_cells`), the last of a cell named
/// twice, as a dict kept it.
fn extracted_cells(pdk: &pdk_rust_proto::ledare::Pdk) -> HashMap<String, String> {
    pdk.capacitor_classes
        .iter()
        .filter(|capacitor| !capacitor.extracted_cell.is_empty())
        .map(|capacitor| (capacitor.extracted_cell.clone(), capacitor.cell.clone()))
        .collect()
}

/// What the program failed with, as `<class>: <words>`, or the class alone.
fn failure(class: &str, words: &str) -> String {
    if words.is_empty() {
        class.to_string()
    } else {
        format!("{class}: {words}")
    }
}

/// How the program ends: having written the report, or the calibration's
/// requests (`DEFERRED`), or failing, with the line that says why.
enum Ended {
    Written,
    Asked,
}

/// What the action writes of `given`'s files, in the order that check.py's
/// `measure_symmetry` read them: the PDK, the circuit, the readings; or,
/// of a calibration asked in process, its requests past the answers given.
fn report(given: &Given) -> Result<Ended, String> {
    let named = Arguments {
        pdk: given.pdk.clone(),
        descriptor: given.descriptor.clone(),
        ..Default::default()
    };
    let pdk = descriptor(&named).map_err(|raised| failed(&raised))?;
    let package: Package = message(&given.circuit).map_err(|raised| failed(&raised))?;
    let readings: SymmetryReadings = message(&given.readings).map_err(|raised| failed(&raised))?;
    let in_process = match (&given.calibration, &given.asked) {
        (Some(calibration), Some(asked)) => {
            let calibration: CalibrationAsked =
                message(calibration).map_err(|raised| failed(&raised))?;
            Some((
                InProcess {
                    asking: Rc::new(Asking::new(answers(&calibration)?)),
                    units: calibration.units,
                },
                asked,
            ))
        }
        _ => None,
    };
    let cells = extracted_cells(&pdk);
    let found = match &in_process {
        Some((asking, _)) if given.plan => {
            signoff_symmetry::report::planned(&package, &pdk.name, &cells, &readings, asking)
        }
        _ => signoff_symmetry::report::report(
            &package,
            &pdk.name,
            &cells,
            &readings,
            in_process.as_ref().map(|(given, _)| given),
        ),
    };
    if let Some((in_process, asked)) = &in_process {
        if let Some(past) = in_process.asking.asked() {
            // The comparison stopped at it: it is asked for.
            write(asked, &requests(&[past], in_process.units).encode_to_vec())
                .map_err(|raised| failed(&raised))?;
            return Ok(Ended::Asked);
        }
        let untaken = in_process.asking.untaken();
        if untaken > 0 {
            return Err(failure(
                "RuntimeError",
                &format!("{untaken} of the calibration's answers weren't asked for"),
            ));
        }
    }
    let found = found.map_err(|raised| failure(&raised.class, &raised.words))?;
    write(&given.report, &found.encode_to_vec()).map_err(|raised| failed(&raised))?;
    Ok(Ended::Written)
}

fn main() {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let given = match arguments(&argv) {
        Ok(given) => given,
        Err(why) => {
            eprintln!("{USAGE}");
            eprintln!("symmetry_report: error: {why}");
            std::process::exit(2);
        }
    };
    match report(&given) {
        Ok(Ended::Written) => {}
        Ok(Ended::Asked) => std::process::exit(DEFERRED),
        Err(line) => {
            eprintln!("{line}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn an_option_is_no_option_s_operand() {
        // argparse's refusal, of `--circuit --pdk --pdk=gf180mcuD`, which
        // took the first `--pdk` as the circuit's file.
        assert_eq!(
            arguments(&argv(&[
                "report",
                "--circuit",
                "--pdk",
                "--pdk=gf180mcuD",
                "--descriptor=d",
                "--readings=r",
                "--report=o",
            ])),
            Err("argument --circuit: expected one argument".to_string())
        );
        // A path of "-", and a negative number, are operands.
        let found = arguments(&argv(&[
            "report",
            "--circuit",
            "-",
            "--pdk",
            "-1.5",
            "--descriptor=d",
            "--readings=r",
            "--report=o",
        ]))
        .unwrap();
        assert_eq!(
            (found.circuit, found.pdk),
            (PathBuf::from("-"), "-1.5".to_string())
        );
        assert_eq!(
            arguments(&argv(&[
                "report",
                "--circuit=c",
                "--pdk=p",
                "--descriptor=d",
                "--readings=r",
                "--report=o",
                "--asked=a",
            ])),
            Err("--calibration and --asked go together".to_string())
        );
    }

    #[test]
    fn the_planner_s_flag_goes_with_its_calibration() {
        let files = [
            "report",
            "--circuit=c",
            "--pdk=p",
            "--descriptor=d",
            "--readings=r",
            "--report=o",
        ];
        let asked = [&files[..], &["--calibration=k", "--asked=a"]].concat();
        let found = arguments(&argv(&[&asked[..], &["--plan"]].concat())).unwrap();
        assert!(found.plan);
        assert!(!arguments(&argv(&asked)).unwrap().plan);
        assert_eq!(
            arguments(&argv(&[&files[..], &["--plan"]].concat())),
            Err("--plan asks the calibration: it goes with --calibration".to_string())
        );
        assert_eq!(
            arguments(&argv(&[&asked[..], &["--plan=yes"]].concat())),
            Err("argument --plan: ignored explicit argument \"yes\"".to_string())
        );
    }
}
