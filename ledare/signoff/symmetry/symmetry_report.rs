// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry check's program, of a block's
//! `:<block>_<pdk>_symmetry_report` action (ledare/ledare.bzl), which
//! check.py's `symmetry-report` was (proposals/done/layout_in_rust.md, step 16h):
//!
//!     symmetry_report report --circuit=<path> --pdk=gf180mcuD
//!         --descriptor=<path> [--extraction=<path> [--cells=<path>]]
//!         --readings=<path> --report=<path>
//!
//! It reads the PDK's descriptor, which its action gives, so that the
//! program, which every block's action of every PDK runs, carries none;
//! the block's extraction's typed result (`--extraction`), whose passives'
//! sizes in whole nanometres the drops attribute currents by
//! (extraction.proto's `Device.size`), so that it reads no setting of the
//! simulator's, where it is given (a fixture's netlist of text has none,
//! and parallel passives without their sizes are refused); the cells that
//! the extraction was extracted from (`--cells`), a block's layout's, whose
//! strips, plates and transistors' fingers hold its devices' points, where
//! they are given, which the comparisons' input holds
//! (`signoff_symmetry::Evidence`; a fixture's extraction has none), which
//! tell the cards of devices in parallel apart where a group's drops, or of
//! MOSFETs the pairs' resistances, read them; the circuit
//! that the block's layout action drew; and the check's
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

use std::ffi::OsString;
use std::path::PathBuf;

use std::rc::Rc;

use buffa::Message;
use calibration_asked_rust_proto::ledare::CalibrationAsked;
use calibration_asked_rust_proto::ledare::calibration_asked::{Request, request};
use circuit_rust_proto::ledare::Package;
use extraction_rust_proto::ledare::Extraction;
use signoff_command::{Help, Option_, Program, Refused, Stored, Style, parse_with};
use signoff_pool_program::{Arguments, DEFERRED, descriptor, failed, message, read, write};
use signoff_symmetry::Evidence;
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
/// empty, and its descriptor's file, the block's extraction's typed result
/// where it has one, the readings and where the report goes; and the
/// calibration's answers so far and where its next requests go, together.
/// The files paths.
fn options(_: &str) -> Vec<Option_> {
    let path = |name: &'static str, required: bool| Option_::stored(name, required).path();
    vec![
        path("--circuit", true),
        Option_::stored("--pdk", true).nonempty(),
        path("--descriptor", true),
        path("--extraction", false),
        path("--cells", false),
        path("--readings", true),
        path("--report", true),
        path("--calibration", false).together("calibration"),
        path("--asked", false).together("calibration"),
    ]
}

/// The command line's files and the PDK's name; and, of readings built in
/// process, the calibration's answers so far and where its next requests
/// go.
#[derive(Debug, Default, PartialEq)]
struct Given {
    circuit: PathBuf,
    pdk: String,
    descriptor: PathBuf,
    extraction: Option<PathBuf>,
    cells: Option<PathBuf>,
    readings: PathBuf,
    report: PathBuf,
    calibration: Option<PathBuf>,
    asked: Option<PathBuf>,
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
        extraction: path("--extraction"),
        cells: path("--cells"),
        readings: path("--readings").unwrap_or_default(),
        report: path("--report").unwrap_or_default(),
        calibration: path("--calibration"),
        asked: path("--asked"),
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
    let extraction: Option<Extraction> = (given.extraction.as_deref())
        .map(message)
        .transpose()
        .map_err(|raised| failed(&raised))?;
    let cells = (given.cells.as_deref())
        .map(read)
        .transpose()
        .map_err(|raised| failed(&raised))?;
    let package: Package = message(&given.circuit).map_err(|raised| failed(&raised))?;
    let evidence = Evidence::of(extraction.as_ref(), cells.as_deref(), &package, &pdk)
        .map_err(|raised| failure(&raised.class, &raised.words))?;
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
    let found = signoff_symmetry::report::report(
        &package,
        &pdk,
        &evidence,
        &readings,
        in_process.as_ref().map(|(given, _)| given),
    );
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
                         --descriptor=DESCRIPTOR [--extraction=EXTRACTION] [--cells=CELLS] \
                         --readings=READINGS --report=REPORT \
                         [--calibration=CALIBRATION --asked=ASKED]\n";

    /// The two lines of a refused command line, its usage and why.
    fn why(argv: &[OsString]) -> String {
        arguments(argv).unwrap_err().printed()
    }

    fn error(words: &str) -> String {
        format!("{USAGE}symmetry_report report: error: {words}\n")
    }

    const FILES: [&str; 7] = [
        "report",
        "--circuit=c",
        "--pdk=p",
        "--descriptor=d",
        "--extraction=x",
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
                extraction: Some(PathBuf::from("x")),
                cells: None,
                readings: PathBuf::from("r"),
                report: PathBuf::from("o"),
                calibration: None,
                asked: None,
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
        // A fixture's netlist of text has no typed result.
        let without = [&FILES[..4], &FILES[5..]].concat();
        assert_eq!(arguments(&argv(&without)).unwrap().extraction, None);
        // A block's layout's cells, beside its extraction.
        let drawn = arguments(&argv(&[&FILES[..], &["--cells=l"]].concat())).unwrap();
        assert_eq!(drawn.cells, Some(PathBuf::from("l")));
        assert_eq!(arguments(&argv(&FILES)).unwrap().cells, None);
        assert_eq!(
            why(&argv(&[&FILES[..], &["--cells=l", "--cells=m"]].concat())),
            error("--cells given twice")
        );
        // `--simulation`, which gave the netlists' unit of length until the
        // extraction's typed result gave the passives' sizes, is refused.
        assert_eq!(
            why(&argv(&[&without[..], &["--simulation=s"]].concat())),
            error("unexpected option \"--simulation\"")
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
        words[5] = bytes(b"--readings=r\xff");
        words.extend([bytes(b"--calibration=k\xfe"), bytes(b"--asked=a\xfd")]);
        let found = arguments(&words).unwrap();
        assert_eq!(found.readings.as_os_str().as_bytes(), b"r\xff");
        assert_eq!(found.calibration.unwrap().as_os_str().as_bytes(), b"k\xfe");
        assert_eq!(found.asked.unwrap().as_os_str().as_bytes(), b"a\xfd");
        let mut words = argv(&FILES);
        words[2] = bytes(b"--pdk=p\xff");
        assert_eq!(why(&words), error("--pdk=\"p\u{fffd}\" isn't UTF-8"));
    }

    /// `--plan`, which symmetry_program.py's `planned` gave for the Python
    /// symmetry planner until step 8 of proposals/done/measurement_api.md, is
    /// refused as any option that the program doesn't take.
    #[test]
    fn the_planners_flag_is_gone() {
        let asked = [&FILES[..], &["--calibration=k", "--asked=a"]].concat();
        assert_eq!(
            arguments(&argv(&asked)).unwrap().calibration,
            Some(PathBuf::from("k"))
        );
        assert_eq!(
            why(&argv(&[&asked[..], &["--plan"]].concat())),
            error("unexpected option \"--plan\"")
        );
    }
}
