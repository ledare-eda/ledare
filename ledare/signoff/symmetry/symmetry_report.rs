// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry check's program, of a block's
//! `:<block>_<pdk>_symmetry_report` action (ledare/ledare.bzl), which
//! check.py's `symmetry-report` was (proposals/done/layout_in_rust.md, step 16h):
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
use std::path::PathBuf;

use std::rc::Rc;

use buffa::Message;
use calibration_asked_rust_proto::ledare::CalibrationAsked;
use calibration_asked_rust_proto::ledare::calibration_asked::{Request, request};
use circuit_rust_proto::ledare::Package;
use signoff_command::{Help, Option_, Program, Refused, Stored, Style, parse_with};
use signoff_pool_program::{Arguments, DEFERRED, descriptor, failed, message, write};
use signoff_symmetry::calibration::{Asked, Asking, InProcess, PassiveUnit};
use symmetry_readings_rust_proto::ledare::SymmetryReadings;
use symmetry_readings_rust_proto::ledare::symmetry_readings::{Sigma, Unit};

/// The program's command and its options.
const SYMMETRY: Program = Program {
    commands: &["report"],
    options,
};

/// No help; each stored option once (the flag may be given again).
const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

/// `report`'s options: the circuit, the PDK by its name, a text, not
/// empty, and its descriptor's file, the readings and where the report
/// goes; the calibration's answers so far and where its next requests go,
/// together; and the planner's flag, within them, as the planner asks the
/// calibration. The files paths.
fn options(_: &str) -> Vec<Option_> {
    let path = |name: &'static str, required: bool| Option_::stored(name, required).path();
    vec![
        path("--circuit", true),
        Option_::stored("--pdk", true).nonempty(),
        path("--descriptor", true),
        path("--readings", true),
        path("--report", true),
        path("--calibration", false).together("calibration"),
        path("--asked", false).together("calibration"),
        Option_::flag("--plan").within("calibration"),
    ]
}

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

/// The `report` command's options of `argv`, as the sign-off programs'
/// parser reads them (`signoff_command`); why not, its two lines.
fn arguments(argv: &[OsString]) -> Result<Given, Refused> {
    let given = parse_with("symmetry_report", SYMMETRY, STYLE, argv)?;
    let path = |name: &str| given.path(name).map(PathBuf::from);
    Ok(Given {
        circuit: path("--circuit").unwrap_or_default(),
        pdk: given.one("--pdk").to_string(),
        descriptor: path("--descriptor").unwrap_or_default(),
        readings: path("--readings").unwrap_or_default(),
        report: path("--report").unwrap_or_default(),
        calibration: path("--calibration"),
        asked: path("--asked"),
        plan: given.given("--plan"),
    })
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
        Err(refused) => {
            eprint!("{}", refused.printed());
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

    const USAGE: &str = "usage: symmetry_report report --circuit=CIRCUIT --pdk=PDK \
                         --descriptor=DESCRIPTOR --readings=READINGS --report=REPORT \
                         [--calibration=CALIBRATION --asked=ASKED [--plan]]\n";

    /// The two lines of a refused command line, its usage and why.
    fn why(argv: &[OsString]) -> String {
        arguments(argv).unwrap_err().printed()
    }

    fn error(words: &str) -> String {
        format!("{USAGE}symmetry_report report: error: {words}\n")
    }

    const FILES: [&str; 6] = [
        "report",
        "--circuit=c",
        "--pdk=p",
        "--descriptor=d",
        "--readings=r",
        "--report=o",
    ];

    #[test]
    fn its_command_line_is_read_strictly() {
        let found = arguments(&argv(&FILES)).unwrap();
        assert_eq!(
            found,
            Given {
                circuit: PathBuf::from("c"),
                pdk: "p".to_string(),
                descriptor: PathBuf::from("d"),
                readings: PathBuf::from("r"),
                report: PathBuf::from("o"),
                calibration: None,
                asked: None,
                plan: false,
            }
        );
        // An option's value follows its `=`, never the next word.
        assert_eq!(
            why(&argv(
                &[&["report", "--circuit", "c"], &FILES[2..]].concat()
            )),
            error("--circuit requires --circuit=<value>")
        );
        assert_eq!(
            why(&argv(&[&FILES[..], &["--pdk=q"]].concat())),
            error("--pdk given twice")
        );
        assert_eq!(
            why(&argv(
                &[&["report", "--pdk="], &FILES[1..2], &FILES[3..]].concat()
            )),
            error("--pdk is empty: give --pdk=<value>")
        );
        assert_eq!(
            why(&argv(&["report", "--pdk=p"])),
            error("missing --circuit, --descriptor, --readings, --report")
        );
        assert_eq!(
            why(&argv(&[&FILES[..], &["--asked=a"]].concat())),
            error("--calibration and --asked go together")
        );
        assert_eq!(
            why(&argv(&[&FILES[..], &["extra"]].concat())),
            error("unexpected argument \"extra\"")
        );
        assert_eq!(
            arguments(&argv(&["nope"])).unwrap_err().printed(),
            "usage: symmetry_report {report} ...\n\
             symmetry_report: error: unknown command \"nope\": expected report\n"
        );
    }

    #[test]
    fn a_path_is_any_bytes_and_the_pdk_s_name_a_text() {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let bytes = |word: &[u8]| OsString::from_vec(word.to_vec());
        let mut words = argv(&FILES);
        words[4] = bytes(b"--readings=r\xff");
        words.extend([bytes(b"--calibration=k\xfe"), bytes(b"--asked=a\xfd")]);
        let found = arguments(&words).unwrap();
        assert_eq!(found.readings.as_os_str().as_bytes(), b"r\xff");
        assert_eq!(found.calibration.unwrap().as_os_str().as_bytes(), b"k\xfe");
        assert_eq!(found.asked.unwrap().as_os_str().as_bytes(), b"a\xfd");
        let mut words = argv(&FILES);
        words[2] = bytes(b"--pdk=p\xff");
        assert_eq!(why(&words), error("--pdk=\"p\u{fffd}\" isn't UTF-8"));
    }

    #[test]
    fn the_planner_s_flag_goes_with_its_calibration() {
        let asked = [&FILES[..], &["--calibration=k", "--asked=a"]].concat();
        let found = arguments(&argv(&[&asked[..], &["--plan"]].concat())).unwrap();
        assert!(found.plan);
        assert_eq!(found.calibration, Some(PathBuf::from("k")));
        assert_eq!(found.asked, Some(PathBuf::from("a")));
        assert!(!arguments(&argv(&asked)).unwrap().plan);
        // Twice, as at the base: a flag may be given again.
        let twice = [&asked[..], &["--plan", "--plan"]].concat();
        assert!(arguments(&argv(&twice)).unwrap().plan);
        // The usage shows the flag within the calibration's options, which
        // it goes with.
        let plan = why(&argv(&[&FILES[..], &["--plan"]].concat()));
        assert_eq!(
            plan.lines().next(),
            Some(
                "usage: symmetry_report report --circuit=CIRCUIT --pdk=PDK \
                 --descriptor=DESCRIPTOR --readings=READINGS --report=REPORT \
                 [--calibration=CALIBRATION --asked=ASKED [--plan]]"
            )
        );
        assert_eq!(plan, error("--plan goes with --calibration and --asked"));
        assert_eq!(
            why(&argv(&[&asked[..], &["--plan=yes"]].concat())),
            error("--plan takes no value")
        );
    }
}
