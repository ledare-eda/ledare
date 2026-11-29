// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matching check's program, of a block's
//! `:<block>_<pdk>_matching_report` action (ledare/ledare.bzl), which
//! matching.py's `report` command was (proposals/done/layout_in_rust.md, step
//! 16g):
//!
//!     matching_report report --pdk=<pdk> --descriptor=<path>
//!         --signoff=<path> --cells=<path> --circuit=<path>
//!         [--tested=<path> ...] [--origins=<path>] --answers=<path>
//!         --report=<path>
//!
//! It reads the PDK's descriptor and its sign-off file, which its action
//! gives, so that the program, which every block's action of every PDK
//! runs, carries none; the cells that the block's layout action drew and
//! the circuit beside them, of whose top module the cells must be; each
//! `--tested`, the cells that a placed block's own layout action drew,
//! which its own matching test checks; `--origins`, whose code each module
//! that the block places is (matching_origins.proto); and `--answers`, the
//! PDK's catalogue filled from Ledare's estimates of the check's figures,
//! whose `matching.sizes` the non-minimum size holds the groups to. It
//! writes the report that the crate `matching_check` makes (report.rs),
//! binary, whether or not the layout passes, as matching.py wrote it.
//!
//! Without `--origins` and `--tested`, as a sweep runs it, which doesn't
//! read which cells blocks' tests draw, nor whose code the modules are,
//! every shortfall is the block's and no cell is untested.
//!
//! What it fails with it writes to stderr, `<class>: <words>`, the class by
//! its traceback's name, and exits 1, for ledare/signoff/programs.py to
//! raise again. Its command line is read by the sign-off programs' parser
//! (`signoff_command`): each option exactly `--option=value`, once, but
//! `--tested`, a path as the system gives it and the PDK's name UTF-8 and
//! not empty; a line that it doesn't read ends it with its usage and why,
//! `matching_report report: error: ...`, and status 2.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::PathBuf;

use buffa::Message;
use cell_tree::Tree;
use circuit_rust_proto::ledare::Package;
use matching_check::{Fault, Given, line, report, sizes_of};
use matching_origins_rust_proto::ledare::MatchingOrigins;
use pdk_rust_proto::ledare::Pdk;
use quantity_rust_proto::ledare::Quantity;
use signoff_answers_rust_proto::ledare::SignoffAnswers;
use signoff_command::{Help, Option_, Program, Refused, Stored, Style, parse_with};
use signoff_pool_program::{decoded, failed, read, refused_cells, write};
use signoff_readings::{Class, Raised};
use signoff_rust_proto::ledare::Signoff;
use signoff_rust_proto::ledare::matched_sizes::Answer;

/// The program's command and its options.
const MATCHING: Program = Program {
    commands: &["report"],
    options,
};

/// No help; each stored option once (`--tested`, appended, once for each
/// tested cell).
const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

/// `report`'s options: the PDK by its name, a text, not empty, and its
/// descriptor's and sign-off files; the cells and the circuit; each
/// `--tested`; `--origins`; the answers and where the report goes; the
/// files paths.
fn options(_: &str) -> Vec<Option_> {
    let path = |name: &'static str, required: bool| Option_::stored(name, required).path();
    vec![
        Option_::stored("--pdk", true).nonempty(),
        path("--descriptor", true),
        path("--signoff", true),
        path("--cells", true),
        path("--circuit", true),
        Option_::appended("--tested").path(),
        path("--origins", false),
        path("--answers", true),
        path("--report", true),
    ]
}

/// The command line's files and the PDK's name.
#[derive(Debug, Default, PartialEq)]
struct Arguments {
    pdk: String,
    descriptor: PathBuf,
    signoff: PathBuf,
    cells: PathBuf,
    circuit: PathBuf,
    tested: Vec<PathBuf>,
    origins: Option<PathBuf>,
    answers: PathBuf,
    report: PathBuf,
}

/// The `report` command's options of `argv`, as the sign-off programs'
/// parser reads them (`signoff_command`); why not, its two lines.
fn arguments(argv: &[OsString]) -> Result<Arguments, Refused> {
    let given = parse_with("matching_report", MATCHING, STYLE, argv)?;
    let path = |name: &str| given.path(name).map(PathBuf::from).unwrap_or_default();
    Ok(Arguments {
        pdk: given.one("--pdk").to_string(),
        descriptor: path("--descriptor"),
        signoff: path("--signoff"),
        cells: path("--cells"),
        circuit: path("--circuit"),
        tested: given
            .paths("--tested")
            .into_iter()
            .map(PathBuf::from)
            .collect(),
        origins: given.path("--origins").map(PathBuf::from),
        answers: path("--answers"),
        report: path("--report"),
    })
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
    if let Err(line) = run(&given) {
        eprintln!("{line}");
        std::process::exit(1);
    }
}

/// What the program failed with, as the last line of Python's traceback.
fn raised(raised: Raised) -> String {
    failed(&raised)
}

/// The file at `path`, decoded as `M`, or the line of what the Python
/// raised reading it.
fn message<M: Message + buffa::MessageName>(path: &std::path::Path) -> Result<M, String> {
    decoded(&read(path).map_err(raised)?).map_err(raised)
}

/// The PDK's descriptor, compiled from ledare/pdk/<name>.txtpb, as its
/// action gives it: of the PDK that `--pdk` names, else the
/// FileNotFoundError of pdk.py's `load`, which found no descriptor of that
/// name.
fn descriptor(given: &Arguments) -> Result<Pdk, String> {
    let unknown = || {
        line(
            "FileNotFoundError",
            &format!(
                "_main/ledare/pdk/{}.binpb is not in the runfiles; is the PDK a dependency?",
                given.pdk
            ),
        )
    };
    let bytes = match read(&given.descriptor) {
        Err(error) if error.class == Class::Os("FileNotFoundError") => return Err(unknown()),
        bytes => bytes.map_err(raised)?,
    };
    let found: Pdk = decoded(&bytes).map_err(raised)?;
    if found.name != given.pdk {
        return Err(unknown());
    }
    Ok(found)
}

/// The cells at `path`, read as `from_library` made them.
fn cells(path: &std::path::Path) -> Result<Tree, String> {
    let bytes = read(path).map_err(raised)?;
    let library = Tree::decoded(&bytes).map_err(|r| raised(refused_cells(r)))?;
    Tree::of(library, bytes).map_err(|r| raised(refused_cells(r)))
}

/// Poly's typical resistance per square on the PDK, in ohms, by which the
/// same wiring meshes a net's poly: its sign-off file's
/// (`Signoff.poly_resistance`), the file taken whole as signoff.py's
/// `load` took it; None where it gives none (matching.py's `poly_ohms`).
fn poly_ohms(pdk: &Pdk, path: &std::path::Path) -> Result<Option<f64>, Fault> {
    let signoff: Signoff = message(path).map_err(Fault::Raised)?;
    signoff_file::whole(pdk, &signoff).map_err(|r| Fault::Raised(raised(r)))?;
    let given = signoff
        .poly_resistance
        .as_option()
        .cloned()
        .unwrap_or_default();
    if given.layer != "poly" || !given.typical.is_set() {
        return Ok(None);
    }
    let unset = Quantity::default();
    let ohms = quantity::value_in(given.typical.as_option().unwrap_or(&unset), "ohm").map_err(
        |error| Fault::Raised(raised(Raised::new(Class::QuantityError, error.to_string()))),
    )?;
    Ok((ohms > 0.0).then_some(ohms))
}

/// The report that the action writes of `given`'s files, as matching.py's
/// `measure` read them: the descriptor, the cells, the circuit, the
/// answers, the PDK's rules, the tested cells and the origins, in its
/// order.
fn run(given: &Arguments) -> Result<(), String> {
    let pdk = descriptor(given)?;
    let tree = cells(&given.cells)?;
    let package: Package = message(&given.circuit)?;
    if tree.name(0) != package.top {
        return Err(line(
            "ValueError",
            &format!(
                "the cells are of {}, not of {}'s top module, {}",
                tree.name(0),
                given.circuit.display(),
                package.top
            ),
        ));
    }
    let answers: SignoffAnswers = message(&given.answers)?;
    let filled = answers.answers.as_option().cloned().unwrap_or_default();
    let matching = filled.matching.as_option().cloned().unwrap_or_default();
    let multiple = match matching.sizes.as_option().and_then(|s| s.answer.as_ref()) {
        Some(Answer::LeastMultiple(multiple)) => Some(*multiple),
        _ => None,
    };
    let sizes = sizes_of(&pdk, multiple);
    let estimated = (answers.fills.iter())
        .filter(|fill| fill.hazard == "matching")
        .cloned()
        .collect();
    // The PDK's rules, as the Python made its Tech before it read the
    // tested cells.
    if let Err(error) = tech::Tech::new(pdk.clone()) {
        return Err(match error {
            tech::Error::Rules(words) => line("ledare.layout.tech.TechError", &words),
            tech::Error::NoGrid => line("ZeroDivisionError", &error.to_string()),
            tech::Error::Overflow => line("OverflowError", &error.to_string()),
            tech::Error::NoStep => line("IndexError", &error.to_string()),
        });
    }
    let tested = tested(given, &tree, &pdk)?;
    let foreign = match &given.origins {
        None => None,
        Some(path) => {
            let found: MatchingOrigins = message(path)?;
            Some(
                (found.foreign.iter())
                    .map(|entry| (entry.module.clone(), entry.whose.clone()))
                    .collect::<HashMap<String, String>>(),
            )
        }
    };
    let made = Given {
        package: &package,
        pdk: &pdk,
        sizes,
        estimated,
        tested,
        foreign,
    };
    let found = report(&tree, &made, || poly_ohms(&pdk, &given.signoff))?;
    write(&given.report, &found.encode_to_vec()).map_err(raised)
}

/// The fingerprints of the cells placed in `tree`, at any depth, that their
/// blocks' own matching tests check, of those that `--tested` names
/// (matching.py's `tested_cells`): each the cells that a child's layout
/// action drew on the PDK, read rather than drawn again, a ValueError of
/// cells drawn on another PDK; only a block placed here is read.
fn tested(given: &Arguments, tree: &Tree, pdk: &Pdk) -> Result<HashSet<String>, String> {
    let top = tree.name(0);
    let placed: HashSet<&str> = (0..tree.cells().len())
        .map(|at| tree.name(at))
        .filter(|&name| name != top)
        .collect();
    let mut found = HashSet::new();
    for path in &given.tested {
        let bytes = read(path).map_err(raised)?;
        let library = Tree::decoded(&bytes).map_err(|r| raised(refused_cells(r)))?;
        if library.pdk != pdk.name {
            return Err(line(
                "ValueError",
                &format!(
                    "{} has the cells of {} on {}, not on {}",
                    path.display(),
                    library.top,
                    library.pdk,
                    pdk.name
                ),
            ));
        }
        if placed.contains(library.top.as_str()) {
            let cell = Tree::of(library, bytes).map_err(|r| raised(refused_cells(r)))?;
            let prints = matching_check::fingerprints(&cell).map_err(|fault| match fault {
                Fault::Raised(line) | Fault::Reported(line) => line,
            })?;
            found.insert(prints[0].clone());
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    const USAGE: &str = "usage: matching_report report --pdk=PDK --descriptor=DESCRIPTOR \
                         --signoff=SIGNOFF --cells=CELLS --circuit=CIRCUIT [--tested=TESTED] \
                         [--origins=ORIGINS] --answers=ANSWERS --report=REPORT\n";

    fn refused(words: &[&str]) -> String {
        arguments(&argv(words)).unwrap_err().printed()
    }

    #[test]
    fn its_command_line_is_read_strictly() {
        let given = [
            "report",
            "--pdk=gf180mcuD",
            "--descriptor=d.binpb",
            "--signoff=s.binpb",
            "--cells=c.binpb",
            "--circuit=p.binpb",
            "--tested=a.binpb",
            "--tested=b.binpb",
            "--answers=a",
            "--report=r",
        ];
        let found = arguments(&argv(&given)).unwrap();
        assert_eq!(found.pdk, "gf180mcuD");
        assert_eq!(found.descriptor, PathBuf::from("d.binpb"));
        assert_eq!(found.tested.len(), 2);
        assert_eq!(found.origins, None);
        for (words, why) in [
            (
                vec!["report", "--pdk=p"],
                "missing --descriptor, --signoff, --cells, --circuit, --answers, --report",
            ),
            ([&given[..], &["--pdk=q"]].concat(), "--pdk given twice"),
            (
                [&["report", "--pdk="], &given[2..]].concat(),
                "--pdk is empty: give --pdk=<value>",
            ),
            (
                [&["report", "--descriptor", "d"], &given[3..]].concat(),
                "--descriptor requires --descriptor=<value>",
            ),
            (
                vec!["report", "--cells"],
                "--cells requires --cells=<value>",
            ),
            (vec!["report", "-h"], "unexpected option \"-h\""),
        ] {
            assert_eq!(
                refused(&words),
                format!("{USAGE}matching_report report: error: {why}\n"),
                "{words:?}"
            );
        }
        assert_eq!(
            refused(&["other"]),
            "usage: matching_report {report} ...\nmatching_report: error: unknown command \
             \"other\": expected report\n"
        );
    }

    #[test]
    fn a_path_is_any_bytes_each_tested_one_apart() {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let bytes = |word: &[u8]| OsString::from_vec(word.to_vec());
        let words = [
            &b"report"[..],
            b"--pdk=gf180mcuD",
            b"--descriptor=d\xff",
            b"--signoff=s",
            b"--cells=c",
            b"--circuit=p",
            b"--tested=a\xfe",
            b"--tested=b\xfd",
            b"--origins=o\xfc",
            b"--answers=a",
            b"--report=r\xfb",
        ]
        .map(bytes);
        let found = arguments(&words).unwrap();
        let raw = |path: &PathBuf| path.as_os_str().as_bytes().to_vec();
        assert_eq!(raw(&found.descriptor), b"d\xff");
        assert_eq!(
            found.tested.iter().map(raw).collect::<Vec<_>>(),
            [b"a\xfe".to_vec(), b"b\xfd".to_vec()]
        );
        assert_eq!(raw(found.origins.as_ref().unwrap()), b"o\xfc");
        assert_eq!(raw(&found.report), b"r\xfb");
        let mut text = words.to_vec();
        text[1] = bytes(b"--pdk=g\xff");
        assert_eq!(
            arguments(&text).unwrap_err().printed(),
            format!("{USAGE}matching_report report: error: --pdk=\"g\u{fffd}\" isn't UTF-8\n")
        );
    }
}
