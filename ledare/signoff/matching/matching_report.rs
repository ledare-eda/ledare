// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matching check's program, of a block's
//! `:<block>_<pdk>_matching_report` action (ledare/ledare.bzl), which
//! matching.py's `report` command was (proposals/done/layout_in_rust.md, step
//! 16g):
//!
//!     matching_report report --pdk=<pdk> --descriptor=<path>
//!         --cells=<path> --circuit=<path> [--tested=<path> ...]
//!         [--self-index=<path> [--tested-index=<path> ...]
//!         [--child-evidence=<path> ...] [--evidence=<path>]]
//!         [--origins=<path>] [--config=<path>] --report=<path>
//!
//! It reads the PDK's descriptor, which its action gives, so that the
//! program, which every block's action of every PDK runs, carries none; the
//! cells that the block's layout action drew and the circuit beside them,
//! of whose top module the cells must be; which cells placed blocks' own
//! matching tests check, either as each `--tested`, the cells that a
//! placed block's own layout action drew, or, as its action gives them, as
//! the block's own tested index, `--self-index`, and each `--tested-index`,
//! those of the targets below it, at any depth (matching_index.proto,
//! matching_scope.rs), but not both; only with the indices, each
//! `--child-evidence`, the matching evidence of one of the block's direct
//! children, what its own report measured of its cell by itself, which the
//! report compares a placed child's groups with rather than measuring the
//! child's cell again (baselines.rs; a verified child's that isn't given
//! is measured again); `--origins`, whose code each module
//! that the block places is (matching_origins.proto); and `--config`, the
//! PDK's matching configuration (matching_config.proto, `PdkInfo.matching`):
//! its figures filled from Ledare's estimates, whose `matching.sizes` the
//! non-minimum size holds the groups to, the fill's records, and poly's
//! resistance, by which the same wiring meshes a net's poly; none of them
//! where the PDK gives no configuration. It writes the report that the crate
//! `matching_check` makes (report.rs), binary, whether or not the layout
//! passes, as matching.py wrote it; and, as `--evidence`, which only goes
//! with the indices, the target's matching evidence of the same measurement
//! (matching_evidence.proto, evidence.rs): the target and its cell as its
//! own index names them, and what the measurement was made of, the circuit,
//! the descriptor and the configuration as it read them and the target's
//! coverage (decisions/signoff.md, "A matching report's action writes the
//! target's matching evidence beside its report, ...").
//!
//! Without `--origins`, `--tested` and the indices, as a direct caller that
//! gives neither runs it (matching_program.py's `report`), which doesn't
//! say which cells blocks' tests draw, nor whose code the modules are,
//! every shortfall is the block's and no cell is untested.
//!
//! What it fails with it writes to stderr, `<class>: <words>`, the class by
//! its traceback's name, and exits 1, for ledare/signoff/programs.py to
//! raise again. Its command line is read by the sign-off programs' parser
//! (`signoff_command`): each option exactly `--option=value`, once, but
//! `--tested`, `--tested-index` and `--child-evidence`, a path as the
//! system gives it and the PDK's name UTF-8 and not empty; a line that it
//! doesn't read, `--tested` with the indices among it, ends it with its
//! usage and why, `matching_report report: error: ...`, and status 2.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::PathBuf;

use buffa::Message;
use cell_tree::Tree;
use circuit_rust_proto::ledare::Package;
use matching_check::baselines::Imported;
use matching_check::evidence::{CONFIGURATION, DESCRIPTOR, Identity, Provenance, circuit, digest};
use matching_check::{Coverage, Fault, Given, Inputs, Scoped, line, measurement, sizes_of};
use matching_config_rust_proto::ledare::MatchingConfig;
use matching_evidence_rust_proto::ledare::MatchingEvidence;
use matching_index_rust_proto::ledare::MatchingIndex;
use matching_origins_rust_proto::ledare::MatchingOrigins;
use matching_scope::Scope;
use pdk_rust_proto::ledare::Pdk;
use quantity_rust_proto::ledare::Quantity;
use signoff_command::{Help, Option_, Program, Refused, Stored, Style, parse_with, refusal};
use signoff_pool_program::{decoded, failed, missing_descriptor, read, refused_cells, write};
use signoff_readings::{Class, Raised};
use signoff_rust_proto::ledare::matched_sizes::Answer;

/// The program's command and its options.
const MATCHING: Program = Program {
    commands: &["report"],
    options,
};

/// No help; each stored option once (`--tested`, `--tested-index` and
/// `--child-evidence`, appended, once for each tested cell, index or
/// child's evidence).
const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

/// `report`'s options: the PDK by its name, a text, not empty, and its
/// descriptor; the cells and the circuit; each `--tested`; the block's own
/// index and, only with it, each `--tested-index`, each `--child-evidence`
/// and where the evidence goes; `--origins`; the PDK's matching
/// configuration and where the report goes; the files paths.
fn options(_: &str) -> Vec<Option_> {
    let path = |name: &'static str, required: bool| Option_::stored(name, required).path();
    vec![
        Option_::stored("--pdk", true).nonempty(),
        path("--descriptor", true),
        path("--cells", true),
        path("--circuit", true),
        Option_::appended("--tested").path(),
        path("--self-index", false).together("scoped"),
        Option_::appended("--tested-index").path().within("scoped"),
        Option_::appended("--child-evidence")
            .path()
            .within("scoped"),
        path("--evidence", false).within("scoped"),
        path("--origins", false),
        path("--config", false),
        path("--report", true),
    ]
}

/// The command line's files and the PDK's name.
#[derive(Debug, Default, PartialEq)]
struct Arguments {
    pdk: String,
    descriptor: PathBuf,
    cells: PathBuf,
    circuit: PathBuf,
    tested: Vec<PathBuf>,
    self_index: Option<PathBuf>,
    tested_index: Vec<PathBuf>,
    child_evidence: Vec<PathBuf>,
    evidence: Option<PathBuf>,
    origins: Option<PathBuf>,
    config: Option<PathBuf>,
    report: PathBuf,
}

/// The `report` command's options of `argv`, as the sign-off programs'
/// parser reads them (`signoff_command`); why not, its two lines: of
/// `--tested` with the indices too, as the cells that blocks' own tests
/// check are given one way or the other.
fn arguments(argv: &[OsString]) -> Result<Arguments, Refused> {
    let given = parse_with("matching_report", MATCHING, STYLE, argv)?;
    let path = |name: &str| given.path(name).map(PathBuf::from).unwrap_or_default();
    let paths =
        |name: &str| -> Vec<PathBuf> { given.paths(name).into_iter().map(PathBuf::from).collect() };
    if given.given("--tested") && given.given("--self-index") {
        return Err(refusal(
            "matching_report",
            MATCHING,
            STYLE,
            "report",
            "give the tested cells as --tested or as --self-index and --tested-index, not both"
                .to_string(),
        ));
    }
    Ok(Arguments {
        pdk: given.one("--pdk").to_string(),
        descriptor: path("--descriptor"),
        cells: path("--cells"),
        circuit: path("--circuit"),
        tested: paths("--tested"),
        self_index: given.path("--self-index").map(PathBuf::from),
        tested_index: paths("--tested-index"),
        child_evidence: paths("--child-evidence"),
        evidence: given.path("--evidence").map(PathBuf::from),
        origins: given.path("--origins").map(PathBuf::from),
        config: given.path("--config").map(PathBuf::from),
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

/// The PDK's compiled descriptor, as its action gives it, and its bytes:
/// of the PDK that `--pdk` names, else the FileNotFoundError of pdk.py's
/// `load`, which found no descriptor of that name.
fn descriptor(given: &Arguments) -> Result<(Pdk, Vec<u8>), String> {
    let unknown = || line("FileNotFoundError", &missing_descriptor(&given.pdk));
    let bytes = match read(&given.descriptor) {
        Err(error) if error.class == Class::Os("FileNotFoundError") => return Err(unknown()),
        bytes => bytes.map_err(raised)?,
    };
    let found: Pdk = decoded(&bytes).map_err(raised)?;
    if found.name != given.pdk {
        return Err(unknown());
    }
    Ok((found, bytes))
}

/// The cells at `path`, read as `from_library` made them.
fn cells(path: &std::path::Path) -> Result<Tree, String> {
    let bytes = read(path).map_err(raised)?;
    let library = Tree::decoded(&bytes).map_err(|r| raised(refused_cells(r)))?;
    Tree::of(library, bytes).map_err(|r| raised(refused_cells(r)))
}

/// Poly's typical resistance per square on the PDK, in ohms, by which the
/// same wiring meshes a net's poly: its matching configuration's
/// (`MatchingConfig.poly_resistance`); None where it gives none (matching.py's
/// `poly_ohms`).
fn poly_ohms(config: &MatchingConfig) -> Result<Option<f64>, Fault> {
    let given = config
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
/// order; and the evidence of the same measurement, where it is asked for.
fn run(given: &Arguments) -> Result<(), String> {
    let (pdk, descriptor_bytes) = descriptor(given)?;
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
    if given.self_index.is_some() {
        matching_check::evidence::check_placements(&tree, &package)
            .map_err(|words| line("ValueError", &words))?;
    }
    // The configuration and its bytes, of which the evidence's digest is;
    // none of either without it.
    let (config, config_bytes): (MatchingConfig, Vec<u8>) = match &given.config {
        Some(path) => {
            let bytes = read(path).map_err(raised)?;
            (decoded(&bytes).map_err(raised)?, bytes)
        }
        None => (MatchingConfig::default(), Vec::new()),
    };
    let matching = config.matching.as_option().cloned().unwrap_or_default();
    let multiple = match matching.sizes.as_option().and_then(|s| s.answer.as_ref()) {
        Some(Answer::LeastMultiple(multiple)) => Some(*multiple),
        _ => None,
    };
    let sizes = sizes_of(&pdk, multiple);
    let estimated = (config.fills.iter())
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
    let scope = match &given.self_index {
        None => None,
        Some(own) => Some(scope(own, &given.tested_index, &pdk)?),
    };
    let (tested, prints) = match &scope {
        None => (tested(given, &tree, &pdk)?, None),
        Some(scope) => {
            if tree.library().pdk != pdk.name {
                return Err(line(
                    "ValueError",
                    &format!(
                        "the cells are on {}, not on {}",
                        tree.library().pdk,
                        pdk.name
                    ),
                ));
            }
            let prints = matching_check::fingerprints(&tree).map_err(|fault| match fault {
                Fault::Raised(line) | Fault::Reported(line) => line,
            })?;
            (scoped(scope, &tree, &prints[0])?, Some(prints))
        }
    };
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
    // What the report read beside the cells and the circuit, of which its
    // evidence is, and its children's is to be.
    let inputs = Inputs {
        descriptor: digest(DESCRIPTOR, &descriptor_bytes),
        configuration: digest(CONFIGURATION, &config_bytes),
    };
    let coverage = match &scope {
        None => Coverage::Flat,
        Some(scope) => Coverage::Scoped(Scoped {
            scope,
            target: scope.root().label.clone(),
            evidence: imported(&given.child_evidence)?,
            inputs: Some(inputs.clone()),
        }),
    };
    let made = Given {
        package: &package,
        pdk: &pdk,
        sizes,
        estimated,
        tested,
        foreign,
        coverage,
    };
    let found = measurement(&tree, &made, prints, || poly_ohms(&config))?;
    write(&given.report, &found.report().encode_to_vec()).map_err(raised)?;
    let (Some(path), Some(scope)) = (&given.evidence, &scope) else {
        return Ok(());
    };
    let root = scope.root();
    // `scoped` has held the root's cell to the cells' top.
    let cell = root.cell.as_ref().expect("a scoped root with a layout");
    let identity = Identity {
        target: root.label.clone(),
        fingerprint: cell.fingerprint.clone(),
        provenance: Provenance {
            circuit: circuit(&package, &package.top).map_err(|words| line("ValueError", &words))?,
            descriptor: inputs.descriptor,
            configuration: inputs.configuration,
            coverage: scope.coverage(&root.label).unwrap_or_default().to_string(),
        },
    };
    write(path, &found.evidence(&identity).encode_to_vec()).map_err(raised)
}

/// The children's matching evidence at `paths`, each decoded, with its path
/// as the report's refusals name it: a DecodeError of a file that is no
/// evidence. What it says is checked where it is bound to its target
/// (matching_check's baselines.rs).
fn imported(paths: &[PathBuf]) -> Result<Vec<Imported>, String> {
    (paths.iter())
        .map(|path| {
            Ok(Imported {
                source: path.display().to_string(),
                evidence: message::<MatchingEvidence>(path)?,
            })
        })
        .collect()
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

/// The scope of the block's own tested index at `own`, resolved through
/// `below`, those of the targets below it (matching_scope.rs): a
/// ValueError of an index that it refuses, or of a graph that isn't whole.
fn scope(own: &std::path::Path, below: &[PathBuf], pdk: &Pdk) -> Result<Scope, String> {
    let given = |path: &std::path::Path| -> Result<matching_scope::Given, String> {
        Ok(matching_scope::Given {
            source: path.display().to_string(),
            index: message::<MatchingIndex>(path)?,
        })
    };
    let root = given(own)?;
    let tested = (below.iter())
        .map(|path| given(path))
        .collect::<Result<Vec<_>, String>>()?;
    Scope::of(&pdk.name, &root, &tested).map_err(|words| line("ValueError", &words))
}

/// The fingerprints of the cells that `scope`'s targets below its root
/// drew, of those whose names are placed in `tree`, as `tested` reads them
/// of `--tested`: the same set where both are given the same targets'
/// cells, which says, at any depth, that a placed cell of another block's
/// code isn't untested. Which placements are the report's verified
/// children is the scope's to say, of its root's direct children alone
/// (matching_check's `Coverage::Scoped`). The root's own index is to name
/// `tree`'s top, by its name and its fingerprint: a ValueError of one
/// without a layout or of another cell.
fn scoped(scope: &Scope, tree: &Tree, fingerprint: &str) -> Result<HashSet<String>, String> {
    let top = tree.name(0);
    let root = scope.root();
    let Some(cell) = &root.cell else {
        return Err(line(
            "ValueError",
            &format!(
                "the cells are of {top}, but {}'s matching index has no layout",
                root.label
            ),
        ));
    };
    if cell.name != top || fingerprint != cell.fingerprint {
        return Err(line(
            "ValueError",
            &format!(
                "the cells are of {top}, not of the cell {} that {}'s matching index \
                 names, as its layout drew it",
                cell.name, root.label
            ),
        ));
    }
    let placed: HashSet<&str> = (0..tree.cells().len())
        .map(|at| tree.name(at))
        .filter(|&name| name != top)
        .collect();
    Ok((scope.below())
        .filter_map(|target| target.cell.as_ref())
        .filter(|cell| placed.contains(cell.name.as_str()))
        .map(|cell| cell.fingerprint.clone())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    const USAGE: &str = "usage: matching_report report --pdk=PDK --descriptor=DESCRIPTOR \
                         --cells=CELLS --circuit=CIRCUIT [--tested=TESTED] \
                         [--self-index=SELF_INDEX [--tested-index=TESTED_INDEX] \
                         [--child-evidence=CHILD_EVIDENCE] [--evidence=EVIDENCE]] \
                         [--origins=ORIGINS] [--config=CONFIG] --report=REPORT\n";

    fn refused(words: &[&str]) -> String {
        arguments(&argv(words)).unwrap_err().printed()
    }

    #[test]
    fn its_command_line_is_read_strictly() {
        let given = [
            "report",
            "--pdk=gf180mcuD",
            "--descriptor=d.binpb",
            "--cells=c.binpb",
            "--circuit=p.binpb",
            "--tested=a.binpb",
            "--tested=b.binpb",
            "--config=a",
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
                "missing --descriptor, --cells, --circuit, --report",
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
            (
                [&given[..6], &["--tested-index=i", "--report=r"]].concat(),
                "--tested-index goes with --self-index",
            ),
            (
                [&given[..], &["--evidence=e"]].concat(),
                "--evidence goes with --self-index",
            ),
            (
                [&given[..], &["--child-evidence=c"]].concat(),
                "--child-evidence goes with --self-index",
            ),
            (
                [&given[..], &["--self-index=s"]].concat(),
                "give the tested cells as --tested or as --self-index and --tested-index, \
                 not both",
            ),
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
            b"--cells=c",
            b"--circuit=p",
            b"--tested=a\xfe",
            b"--tested=b\xfd",
            b"--origins=o\xfc",
            b"--config=a",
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
        let scoped = [
            &words[..5],
            &[
                bytes(b"--self-index=s\xfa"),
                bytes(b"--tested-index=x\xf9"),
                bytes(b"--tested-index=y\xf8"),
                bytes(b"--child-evidence=c\xf6"),
                bytes(b"--child-evidence=d\xf5"),
                bytes(b"--evidence=e\xf7"),
                bytes(b"--report=r"),
            ],
        ]
        .concat();
        let found = arguments(&scoped).unwrap();
        assert!(found.tested.is_empty());
        assert_eq!(raw(found.self_index.as_ref().unwrap()), b"s\xfa");
        assert_eq!(
            found.tested_index.iter().map(raw).collect::<Vec<_>>(),
            [b"x\xf9".to_vec(), b"y\xf8".to_vec()]
        );
        assert_eq!(
            found.child_evidence.iter().map(raw).collect::<Vec<_>>(),
            [b"c\xf6".to_vec(), b"d\xf5".to_vec()]
        );
        assert_eq!(raw(found.evidence.as_ref().unwrap()), b"e\xf7");
        let mut text = words.to_vec();
        text[1] = bytes(b"--pdk=g\xff");
        assert_eq!(
            arguments(&text).unwrap_err().printed(),
            format!("{USAGE}matching_report report: error: --pdk=\"g\u{fffd}\" isn't UTF-8\n")
        );
    }
}
