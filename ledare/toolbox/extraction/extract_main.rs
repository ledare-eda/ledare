// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The toolbox's extraction program, which the PDK's extraction tool names
//! and the layout's extraction action runs (`LedareExtract`), and a sweep and
//! the tests as a process (ledare/layout/extraction_check.py;
//! proposals/done/layout_in_rust.md, step 11): a layout extracted with its
//! parasitics, flat, with the net names of its schematic (a binary Package),
//! whose devices are the schematic's and the dummies that the layout's cells
//! report (a binary Library), each transistor with its diffusion (the
//! crate `extraction`'s extract.rs, of this package):
//!
//!     extract_program --gds=<path> [--cells=<path>] [--dummies=<path>]
//!         [--circuit=<path>]
//!         (--pdk-manifest=<path> |
//!          --descriptor=<path> --spice-card-format=<path> --pdk-root=<path>)
//!         (--config=<path> | --magicrc=<path>) --magic=<path>
//!         --extraction=<extraction.binpb> [--workdir=<path>]
//!
//! It writes the extraction's typed result (a binary `ledare.Extraction`,
//! ledare/circuit/extraction.proto) to `--extraction`, and no SPICE text of
//! it: a block of the extraction is a module of its cards
//! (ledare/layout/extracted.py), which the simulator writes its own text of
//! (decisions/netlists_and_simulation.md, "Ledare writes the SPICE that
//! ngspice reads of an extracted block from the block's typed cards, ...").
//!
//! Without `--circuit`, the nets' names are checked against no schematic,
//! and the message's ports are in Magic's order; without `--cells`, the
//! layout's cells turn no MIM capacitor. The dummies
//! are those that the cells of `--dummies` report, where it is given, a
//! Library as `--cells` is, else those of `--cells`', else none: a caller
//! that states the dummies apart from the cells, as verified.py's
//! `extract_verified` does, gives them so.
//!
//! `--config` is the extraction tool's configuration (a binary
//! `ledare.toolbox.extraction.ExtractionConfig`), whose Magic rc file is
//! relative to the PDK's root: the extraction's action gives it, and a
//! configuration that names its rc file by an absolute path or through `..`
//! is refused, as it would name a file outside the PDK's files that the
//! action reads, which Bazel doesn't track. `--magicrc`, in its place, is the
//! rc file by its own path, anywhere: for a test that starts Magic with a
//! changed copy of the PDK's (ledare/layout/check_test.py's scaled
//! technology), which no action does. The PDK's descriptor, its cards'
//! facts (a binary `ledare.toolbox.spice.CardFormat`, by which it reads
//! Magic's netlist, in whose unit of length the netlist states sizes) and its
//! root are resolved from `--pdk-manifest` (a binary `ledare.PdkManifest`), or
//! given directly by `--descriptor`, `--spice-card-format` and `--pdk-root`, as the
//! extraction's action gives them.
//! Magic runs in `--workdir`, which is kept; else in a temporary
//! directory of the owner's alone, removed after, whose logs it prints where a
//! tool fails, as extract.py printed them. The GDS is resolved as Python's
//! `Path.resolve` resolves it, and Magic's wrapper and `PDK_ROOT` are made
//! absolute, not resolved. Options are parsed with `lexopt` strictly as
//! `--flag=value` (no space-separated values, `--`, short options,
//! `-h`/`--help`, or prefix abbreviations); path options keep raw `OsString`
//! bytes. What it fails with at runtime it writes to stderr, `<class>: <words>`,
//! the class by its traceback's name, and exits 1; a command line that it
//! doesn't read writes two-line `usage:` / `extract_program: error:` stderr and
//! exits 2.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};

use buffa::Message;
use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use cell_rust_proto::ledare::Library as Cells;
use circuit_rust_proto::ledare::Package;
use config_rust_proto::ledare::toolbox::extraction::ExtractionConfig;
use extraction::extract::{self, Schematic, Stop, Tools, reported_dummies};
use lexopt::Arg;
use pdk_manifest::{Error as ManifestError, LoadedManifest};
use pdk_rust_proto::ledare::Pdk;

/// The program's path in Ledare's repository, by which it tells its runfiles
/// from a caller's.
const OWN: &str = "ledare/toolbox/extraction/extract_program";

/// eda.py's ToolError, as a traceback names it.
const TOOL_ERROR: &str = "ledare.layout.eda.ToolError";

const USAGE: &str = "usage: extract_program --gds=GDS [--cells=CELLS] [--dummies=DUMMIES] \
                     [--circuit=CIRCUIT] (--pdk-manifest=MANIFEST | --descriptor=DESCRIPTOR \
                     --spice-card-format=SPICE_CARD_FORMAT --pdk-root=PDK_ROOT) \
                     (--config=CONFIG | --magicrc=MAGICRC) \
                     --magic=MAGIC --extraction=EXTRACTION [--workdir=WORKDIR]";

const REQUIRED: [&str; 3] = ["gds", "magic", "extraction"];

fn next_is_double_dash(parser: &mut lexopt::Parser) -> bool {
    parser
        .try_raw_args()
        .and_then(|raw| raw.peek().map(|arg| arg == "--"))
        .unwrap_or(false)
}

/// Parses `argv` (program name excluded) on `lexopt` strictly as
/// `--flag=value`. Path flags keep raw `OsString` bytes.
fn arguments(argv: &[OsString]) -> Result<BTreeMap<&'static str, OsString>, String> {
    let mut parser = lexopt::Parser::from_args(argv);
    let mut options = BTreeMap::new();
    loop {
        if next_is_double_dash(&mut parser) {
            return Err("unexpected argument \"--\"".to_string());
        }
        match parser.next() {
            Ok(None) => break,
            Ok(Some(Arg::Long(long_name))) => {
                let key = match long_name {
                    "gds" => "gds",
                    "cells" => "cells",
                    "dummies" => "dummies",
                    "circuit" => "circuit",
                    "pdk-manifest" => "pdk-manifest",
                    "descriptor" => "descriptor",
                    "spice-card-format" => "spice-card-format",
                    "pdk-root" => "pdk-root",
                    "config" => "config",
                    "magicrc" => "magicrc",
                    "magic" => "magic",
                    "extraction" => "extraction",
                    "workdir" => "workdir",
                    other => {
                        return Err(format!("unexpected option {:?}", format!("--{other}")));
                    }
                };
                let Some(value) = parser.optional_value() else {
                    return Err(format!("--{key} requires --{key}=<value>"));
                };
                options.insert(key, value);
            }
            Ok(Some(Arg::Short(ch))) => {
                return Err(format!("unexpected option {:?}", format!("-{ch}")));
            }
            Ok(Some(Arg::Value(raw))) => {
                return Err(format!("unexpected argument {:?}", raw.to_string_lossy()));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    let missing: Vec<String> = REQUIRED
        .iter()
        .filter(|name| !options.contains_key(*name))
        .map(|name| format!("--{name}"))
        .collect();
    if !missing.is_empty() {
        return Err(format!("missing {}", missing.join(", ")));
    }
    match (
        options.contains_key("config"),
        options.contains_key("magicrc"),
    ) {
        (true, true) => return Err("--config cannot be combined with --magicrc".to_string()),
        (false, false) => return Err("missing --config or --magicrc".to_string()),
        _ => {}
    }
    match (
        options.contains_key("pdk-manifest"),
        options.contains_key("descriptor"),
        options.contains_key("pdk-root"),
    ) {
        (true, false, false) | (false, true, true) => {}
        (true, _, _) => {
            return Err(
                "--pdk-manifest cannot be combined with --descriptor or --pdk-root".to_string(),
            );
        }
        (false, false, false) => {
            return Err("missing --pdk-manifest or --descriptor and --pdk-root".to_string());
        }
        (false, true, false) => return Err("missing --pdk-root".to_string()),
        (false, false, true) => return Err("missing --descriptor".to_string()),
    }
    // The cards' facts go with the descriptor, as the manifest names both.
    match (
        options.contains_key("pdk-manifest"),
        options.contains_key("spice-card-format"),
    ) {
        (true, true) => {
            Err("--pdk-manifest cannot be combined with --spice-card-format".to_string())
        }
        (false, false) => Err("missing --spice-card-format".to_string()),
        _ => Ok(options),
    }
}

/// Where Magic runs: `--workdir`, kept, or a temporary directory of the
/// program's own, removed after.
struct Workdir {
    path: PathBuf,
    temporary: bool,
}

impl Drop for Workdir {
    fn drop(&mut self) {
        if self.temporary {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

/// Maps a `PdkManifest` error to the `<class>: <words>` contract.
fn manifest_stop(error: ManifestError) -> Stop {
    match error {
        ManifestError::Io(path, io_err) => Stop::from(eda::os_raised(&io_err, &path)),
        ManifestError::Decode(path, words) => Stop::Raised(
            "google.protobuf.message.DecodeError".to_string(),
            format!("{}: {words}", eda::fs_str(path.as_os_str())),
        ),
        ManifestError::NotFound(words) => Stop::Raised("FileNotFoundError".to_string(), words),
        other => Stop::Raised("ValueError".to_string(), other.to_string()),
    }
}

/// The bytes of the file at `path`, or what Python raised.
fn read(path: &Path) -> Result<Vec<u8>, Stop> {
    std::fs::read(path).map_err(|error| Stop::from(eda::os_raised(&error, path)))
}

/// A message of `bytes`, the file `path`'s, or the DecodeError's words, to no
/// limit of buffa's (`build_decode`).
fn decoded<M: Message>(bytes: &[u8], path: &Path) -> Result<M, Stop> {
    build_decode::decode(bytes).map_err(|error| {
        Stop::Raised(
            "google.protobuf.message.DecodeError".to_string(),
            format!("{}: {error}", eda::fs_str(path.as_os_str())),
        )
    })
}

/// The Magic rc file that the extraction tool's configuration at `path`
/// names, relative to the PDK's root, or the ValueError of a configuration
/// that names none, or names it by an absolute path or through `..`, which
/// would name a file outside the PDK's files that the action reads.
fn configured_rc(path: &Path) -> Result<String, Stop> {
    let config: ExtractionConfig = decoded(&read(path)?, path)?;
    let refused = |what: String| {
        Stop::Raised(
            "ValueError".to_string(),
            format!(
                "{}: the extraction tool's configuration {what}",
                eda::fs_str(path.as_os_str())
            ),
        )
    };
    let named = ledare_literals::quoted(&config.magicrc);
    let rc = Path::new(&config.magicrc);
    if config.magicrc.is_empty() {
        return Err(refused("names no magicrc".to_string()));
    }
    let how = if rc.is_absolute() {
        Some(format!("by an absolute path, {named}"))
    } else if rc.components().any(|part| part == Component::ParentDir) {
        Some(format!("by a path through '..', {named}"))
    } else {
        None
    };
    if let Some(how) = how {
        return Err(refused(format!(
            "names its magicrc {how}, where it names the PDK's files under the PDK's root"
        )));
    }
    Ok(config.magicrc)
}

/// The Magic rc file `path`, given by `--magicrc`, made absolute, which
/// Magic's start joins to the PDK's root as it is; or the ValueError of one
/// whose path isn't text, as an rc file's that Magic is given is.
fn given_rc(path: &Path) -> Result<String, Stop> {
    eda::absolute(path)
        .into_os_string()
        .into_string()
        .map_err(|path| {
            Stop::Raised(
                "ValueError".to_string(),
                format!(
                    "--magicrc={}: an rc file's path that isn't UTF-8",
                    eda::fs_str(&path)
                ),
            )
        })
}

/// Resolves a relative CLI path against `BUILD_WORKING_DIRECTORY` when invoked
/// via `bazel run`, leaving absolute paths and build-action paths unchanged.
fn user_path(raw: &OsStr) -> PathBuf {
    let path = Path::new(raw);
    if path.is_relative()
        && let Some(dir) = std::env::var_os("BUILD_WORKING_DIRECTORY")
        && !dir.is_empty()
    {
        return PathBuf::from(dir).join(path);
    }
    path.to_path_buf()
}

fn run(given: &BTreeMap<&'static str, OsString>) -> Result<(), Stop> {
    let path = |name: &str| given.get(name).map(|value| user_path(value.as_os_str()));
    let (descriptor, cards, pdk_root) = if let Some(manifest_path) = path("pdk-manifest") {
        let manifest = LoadedManifest::load(&manifest_path).map_err(manifest_stop)?;
        (
            manifest.descriptor_path().map_err(manifest_stop)?,
            manifest.spice_card_format_path().map_err(manifest_stop)?,
            manifest.root_dir().map_err(manifest_stop)?,
        )
    } else {
        (
            path("descriptor").expect("required"),
            path("spice-card-format").expect("required"),
            path("pdk-root").expect("required"),
        )
    };
    let pdk: Pdk = decoded(&read(&descriptor)?, &descriptor)?;
    let cards: CardFormat = decoded(&read(&cards)?, &cards)?;
    // The netlists' unit of length, in which the extraction reads its
    // passives' sizes, refused before Magic runs where it is none.
    extraction::sizes::unit(cards.length_unit_m).map_err(refused)?;
    let package: Option<Package> = match path("circuit") {
        Some(circuit) => Some(decoded(&read(&circuit)?, &circuit)?),
        None => None,
    };
    let cells: Cells = match path("cells") {
        Some(cells) => decoded(&read(&cells)?, &cells)?,
        None => Cells::default(),
    };
    let rc = match path("config") {
        Some(config) => configured_rc(&config)?,
        None => given_rc(&path("magicrc").expect("required"))?,
    };
    // Not resolved: the wrapper finds Magic in its runfiles, next to it; and
    // `pdk_root` is made absolute without resolving symlinks so Magic finds it
    // after changing into `workdir`.
    let runfiles = eda::Runfiles::of_program(OWN)
        .map(|files| files.variables().to_vec())
        .unwrap_or_default();
    let magic = path("magic").expect("required");
    let tools = Tools {
        magic: eda::absolute(&magic),
        runfiles,
        pdk_root: eda::absolute(&pdk_root),
        rc,
    };
    let gds = eda::resolve(&path("gds").expect("required"))?;
    let turned = turned::standing(&cells, &pdk).map_err(|refusal| match refusal {
        turned::Refusal::Overflow(corners) => Stop::Raised(
            "OverflowError".to_string(),
            format!("a plate stands at {corners}, past the 64 bits of a length in nm"),
        ),
        turned::Refusal::Cycle(name) => Stop::Raised(
            "RecursionError".to_string(),
            format!("cell {name} places itself"),
        ),
    })?;
    let dummies = match path("dummies") {
        Some(file) => reported_dummies(&decoded::<Cells>(&read(&file)?, &file)?),
        None => reported_dummies(&cells),
    };
    let schematic = Schematic {
        package: package.as_ref(),
        dummies,
        turned,
    };
    let place = match path("workdir") {
        Some(workdir) => Workdir {
            path: eda::pathlib(workdir.as_os_str()),
            temporary: false,
        },
        None => Workdir {
            path: eda::temporary_directory(&std::env::temp_dir(), "ledare_extract")?,
            temporary: true,
        },
    };
    let extracted =
        extract::extract_parasitics(&tools, &pdk, &cards, &gds, &place.path, &schematic)
            .map_err(|stop| logged(stop, &place))?;
    // The message, its ports in the schematic's order where it has them.
    let ports: Option<Vec<String>> = (package.as_ref())
        .and_then(|package| (package.modules.iter()).find(|module| module.name == package.top))
        .map(|module| module.ports.iter().map(|port| port.name.clone()).collect());
    let extract::Found {
        gds_sha256,
        naming_problem,
        points,
        estimated_squares,
        own_fill,
        coupling_center,
    } = extracted.found;
    if coupling_center.skipped_large > 0 {
        eprintln!(
            "extract: coupling centering skipped {} port-less resistive net(s) exceeding {} \
             subnodes (left as Magic lumped them)",
            coupling_center.skipped_large,
            extraction::coupling_center::MAX_CENTER_NODES,
        );
    }
    if coupling_center.skipped_ties > 0 {
        eprintln!(
            "extract: coupling centering skipped {} port-less resistive net(s) with more than {} \
             tied median subnodes after secondary tie-breaking (left as Magic lumped them)",
            coupling_center.skipped_ties,
            extraction::coupling_center::MAX_TIE_SET,
        );
    }
    let found = extraction_cards::Found {
        gds_sha256,
        naming_problem,
        points,
        estimated_squares,
        own_fill,
    };
    let mut message =
        extraction_cards::message(&extracted.spice, &found, ports.as_deref()).map_err(malformed)?;
    // Each passive's size in nanometres, which its readers take in place of
    // its parameters in the netlists' unit of length, and which its text
    // doesn't hold.
    extraction::sizes::sized(&mut message, &pdk, cards.length_unit_m).map_err(refused)?;
    // Each diode's junction, of Magic's records of its device, exact on the
    // grid, which its text prints rounded.
    extraction::sizes::junctioned(&mut message, &extracted.junctions);
    // Where each placed block's pin is in the netlist, and a point of each
    // passive's card, which its text doesn't hold.
    message.pins = extracted.pins;
    message.passives = extracted.passives;
    extract::connected(&extracted.spice, &gds, &extracted.netlist)
        .map_err(|stop| logged(stop, &place))?;
    let written = path("extraction").expect("required");
    std::fs::write(&written, message.encode_to_vec())
        .map_err(|error| eda::os_raised(&error, &written))?;
    Ok(())
}

/// A refusal of the extraction's, in `words`.
fn refused(words: String) -> Stop {
    Stop::Raised("refused".to_string(), words)
}

/// The refusal of a netlist that the extraction's message can't hold as it
/// is, or of a message that no text is of, which the extraction never
/// writes.
fn malformed(malformed: extraction_cards::Malformed) -> Stop {
    Stop::Raised(
        "refused".to_string(),
        format!("the extraction's message: {malformed}"),
    )
}

/// `stop`, after Magic's logs of a temporary directory, the extraction's
/// with resistance and the one's that names the nets, as extract.py printed
/// them where a tool failed: each read as Python read it.
fn logged(stop: Stop, place: &Workdir) -> Stop {
    if place.temporary && matches!(stop, Stop::Tool(_)) {
        for log in ["magic.log", "names/magic.log"] {
            let path = place.path.join(log);
            if path.exists() {
                match eda::read_text(&path) {
                    Ok(text) => eprint!("{text}"),
                    Err(raised) => return Stop::from(raised),
                }
            }
        }
    }
    stop
}

fn format_usage_error(usage: &str) -> String {
    let clean = usage.replace('\n', "\\n").replace('\r', "\\r");
    format!("{USAGE}\nextract_program: error: {clean}")
}

fn main() {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let given = match arguments(&argv) {
        Ok(given) => given,
        Err(usage) => {
            eprintln!("{}", format_usage_error(&usage));
            std::process::exit(2);
        }
    };
    if let Err(stop) = run(&given) {
        match stop {
            Stop::Tool(words) => eprintln!("{TOOL_ERROR}: {words}"),
            Stop::Raised(class, words) => eprintln!("{class}: {words}"),
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    fn given(words: &[&[u8]]) -> Result<BTreeMap<&'static str, OsString>, String> {
        arguments(
            &words
                .iter()
                .map(|word| OsString::from_vec(word.to_vec()))
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn its_options_are_read_strictly_as_flag_equals_value_with_raw_paths() {
        let all: [&[u8]; 6] = [
            b"--gds=bad-\xff.gds",
            b"--cells=c-\xfe.binpb",
            b"--circuit=p",
            b"--config=k-\xfb.binpb",
            b"--magic=m",
            b"--extraction=o-\xfd.binpb",
        ];
        let mut with_manifest = all.to_vec();
        with_manifest.push(b"--pdk-manifest=m-\xfc.binpb");
        let found = given(&with_manifest).expect("read");
        assert_eq!(found["gds"].as_bytes(), b"bad-\xff.gds");
        assert_eq!(found["cells"].as_bytes(), b"c-\xfe.binpb");
        assert_eq!(found["config"].as_bytes(), b"k-\xfb.binpb");
        assert_eq!(found["extraction"].as_bytes(), b"o-\xfd.binpb");
        assert_eq!(found["pdk-manifest"].as_bytes(), b"m-\xfc.binpb");
        assert_eq!(found["circuit"], "p");
        // Values starting with `-`, holding spaces, or empty work when attached with `=`.
        let found = given(&[
            b"--gds=-1",
            b"--config=-k",
            b"--magic=-a b",
            b"--descriptor=d-\xff.binpb",
            b"--spice-card-format=s-\xfd.binpb",
            b"--pdk-root=r-\xfe",
            b"--workdir=w-\xff",
            b"--dummies=u-\xff.binpb",
            b"--extraction=e-\xfa.binpb",
        ])
        .expect("read");
        assert_eq!(found["gds"], "-1");
        assert_eq!(found["config"], "-k");
        assert_eq!(found["magic"], "-a b");
        assert_eq!(found["descriptor"].as_bytes(), b"d-\xff.binpb");
        assert_eq!(found["spice-card-format"].as_bytes(), b"s-\xfd.binpb");
        assert_eq!(found["pdk-root"].as_bytes(), b"r-\xfe");
        assert_eq!(found["workdir"].as_bytes(), b"w-\xff");
        assert_eq!(found["dummies"].as_bytes(), b"u-\xff.binpb");
        assert_eq!(found["extraction"].as_bytes(), b"e-\xfa.binpb");
        // The cells, the dummies and the circuit, each optional.
        let found = given(&[
            b"--gds=g",
            b"--config=c",
            b"--magic=m",
            b"--extraction=o",
            b"--pdk-manifest=m",
        ])
        .expect("read");
        assert!(
            ["cells", "dummies", "circuit"]
                .iter()
                .all(|name| !found.contains_key(name))
        );
        // An rc file by its own path, in place of the configuration.
        let found = given(&[
            b"--gds=g",
            b"--magicrc=/x/r-\xf9.magicrc",
            b"--magic=m",
            b"--extraction=o",
            b"--pdk-manifest=m",
        ])
        .expect("read");
        assert_eq!(found["magicrc"].as_bytes(), b"/x/r-\xf9.magicrc");
        assert!(!found.contains_key("config"));
        // Repeated `--pdk-manifest` keeps the last value.
        let found = given(&[
            b"--gds=g",
            b"--config=c",
            b"--magic=m",
            b"--extraction=o",
            b"--pdk-manifest=a.binpb",
            b"--pdk-manifest=b.binpb",
        ])
        .expect("read");
        assert_eq!(found["pdk-manifest"], "b.binpb");
    }

    #[test]
    fn invalid_arguments_help_and_double_dash_are_refused() {
        let base: [&[u8]; 5] = [
            b"--gds=g",
            b"--config=c",
            b"--magic=m",
            b"--extraction=o",
            b"--pdk-manifest=m.binpb",
        ];
        // Missing required flags and `--pdk-manifest` vs `--descriptor`+`--pdk-root` exclusivity.
        assert_eq!(
            given(&[b"--gds=g", b"--config=c", b"--magic=m", b"--extraction=o"]),
            Err("missing --pdk-manifest or --descriptor and --pdk-root".to_string())
        );
        assert_eq!(
            given(&[
                b"--gds=g",
                b"--config=c",
                b"--magic=m",
                b"--extraction=o",
                b"--descriptor=d"
            ]),
            Err("missing --pdk-root".to_string())
        );
        assert_eq!(
            given(&[
                b"--gds=g",
                b"--config=c",
                b"--magic=m",
                b"--extraction=o",
                b"--pdk-root=r"
            ]),
            Err("missing --descriptor".to_string())
        );
        // The cards' facts with the descriptor and the root, and not with
        // the manifest, which names them.
        assert_eq!(
            given(&[
                b"--gds=g",
                b"--config=c",
                b"--magic=m",
                b"--extraction=o",
                b"--descriptor=d",
                b"--pdk-root=r"
            ]),
            Err("missing --spice-card-format".to_string())
        );
        assert_eq!(
            given(&[
                b"--gds=g",
                b"--config=c",
                b"--magic=m",
                b"--extraction=o",
                b"--pdk-manifest=m",
                b"--spice-card-format=s"
            ]),
            Err("--pdk-manifest cannot be combined with --spice-card-format".to_string())
        );
        // The tool's configuration or an rc file of its own path, one of
        // them, whatever names the PDK.
        assert_eq!(
            given(&[
                b"--gds=g",
                b"--magic=m",
                b"--extraction=o",
                b"--pdk-manifest=m"
            ]),
            Err("missing --config or --magicrc".to_string())
        );
        assert_eq!(
            given(&[
                b"--gds=g",
                b"--config=c",
                b"--magicrc=r",
                b"--magic=m",
                b"--extraction=o",
                b"--pdk-manifest=m"
            ]),
            Err("--config cannot be combined with --magicrc".to_string())
        );
        assert_eq!(
            given(&[b"--gds=g"]),
            Err("missing --magic, --extraction".to_string())
        );
        assert_eq!(
            given(&[]),
            Err("missing --gds, --magic, --extraction".to_string())
        );
        let mut both = base.to_vec();
        both.push(b"--descriptor=d");
        assert_eq!(
            given(&both),
            Err("--pdk-manifest cannot be combined with --descriptor or --pdk-root".to_string())
        );
        let mut with_root = base.to_vec();
        with_root.push(b"--pdk-root=r");
        assert_eq!(
            given(&with_root),
            Err("--pdk-manifest cannot be combined with --descriptor or --pdk-root".to_string())
        );

        // Space-separated values and bare flags are refused.
        assert_eq!(
            given(&[
                b"--gds=g",
                b"--circuit",
                b"p",
                b"--magic=m",
                b"--extraction=o",
                b"--pdk-manifest=m"
            ]),
            Err("--circuit requires --circuit=<value>".to_string())
        );
        assert_eq!(
            given(&[
                b"--gds",
                b"-1",
                b"--magic=m",
                b"--extraction=o",
                b"--pdk-manifest=m"
            ]),
            Err("--gds requires --gds=<value>".to_string())
        );
        assert_eq!(
            given(&[
                b"--gds=g",
                b"--magic=m",
                b"--extraction=o",
                b"--pdk-manifest=m",
                b"--workdir"
            ]),
            Err("--workdir requires --workdir=<value>".to_string())
        );

        // Unknown flags, abbreviations, short options, positionals, `--`, and
        // `-h`/`--help` (all forms) are refused.
        assert_eq!(
            given(&[b"--spice=s"]),
            Err("unexpected option \"--spice\"".to_string())
        );
        assert_eq!(
            given(&[b"--pdk=sky130A"]),
            Err("unexpected option \"--pdk\"".to_string())
        );
        assert_eq!(
            given(&[b"--gd=g"]),
            Err("unexpected option \"--gd\"".to_string())
        );
        assert_eq!(given(&[b"-g"]), Err("unexpected option \"-g\"".to_string()));
        assert_eq!(
            given(&[b"extra"]),
            Err("unexpected argument \"extra\"".to_string())
        );
        let mut trailing_dd = base.to_vec();
        trailing_dd.push(b"--");
        assert_eq!(
            given(&trailing_dd),
            Err("unexpected argument \"--\"".to_string())
        );
        assert_eq!(
            given(&[b"--", b"--gds=g"]),
            Err("unexpected argument \"--\"".to_string())
        );
        for help in [
            &b"-h"[..],
            &b"--help"[..],
            &b"-h=x"[..],
            &b"--help=x"[..],
            &b"-hx"[..],
            &b"-hh"[..],
        ] {
            let err = given(&[help]).expect_err("help refused");
            assert!(
                err.starts_with("unexpected option "),
                "help={help:?}, err={err:?}"
            );
        }

        assert_eq!(
            given(&[b"pos_\xff"]),
            Err("unexpected argument \"pos_\u{fffd}\"".to_string())
        );

        // Literal newline vs literal `\n` in unexpected arguments format distinctly
        // on two lines.
        let err_nl = format_usage_error(&given(&[b"bad\narg"]).unwrap_err());
        let err_bs = format_usage_error(&given(&[b"bad\\narg"]).unwrap_err());
        assert_eq!(err_nl.lines().count(), 2, "{err_nl:?}");
        assert_eq!(err_bs.lines().count(), 2, "{err_bs:?}");
        assert_ne!(err_nl, err_bs);
    }

    #[test]
    fn process_exit_codes_and_streams_match_the_contract() {
        use std::process::Command;

        let binary =
            std::env::var_os("EXTRACT_PROGRAM").expect("EXTRACT_PROGRAM set by BUILD.bazel");
        let run_proc = |args: &[&[u8]]| {
            Command::new(&binary)
                .args(args.iter().map(|arg| OsString::from_vec(arg.to_vec())))
                .output()
                .expect("spawn extract_program")
        };

        // Parser refusals exit 2, write nothing to stdout, and write the
        // two-line usage and error to stderr whole.
        for (args, expected_error) in [
            (vec![&b"--help"[..]], "unexpected option \"--help\""),
            (vec![&b"-h"[..]], "unexpected option \"-h\""),
            (vec![&b"--spice=s"[..]], "unexpected option \"--spice\""),
            (
                vec![
                    &b"--gds"[..],
                    &b"g"[..],
                    &b"--magic=m"[..],
                    &b"--extraction=o"[..],
                    &b"--pdk-manifest=m"[..],
                ],
                "--gds requires --gds=<value>",
            ),
            (
                vec![
                    &b"--gds=g"[..],
                    &b"--config=c"[..],
                    &b"--magic=m"[..],
                    &b"--extraction=o"[..],
                    &b"--descriptor=d"[..],
                ],
                "missing --pdk-root",
            ),
            (
                vec![
                    &b"--gds=g"[..],
                    &b"--magic=m"[..],
                    &b"--extraction=o"[..],
                    &b"--pdk-manifest=m"[..],
                ],
                "missing --config or --magicrc",
            ),
        ] {
            let output = run_proc(&args);
            assert_eq!(output.status.code(), Some(2), "args={args:?}");
            assert!(
                output.stdout.is_empty(),
                "args={args:?}, stdout={:?}",
                String::from_utf8_lossy(&output.stdout)
            );
            assert_eq!(
                String::from_utf8_lossy(&output.stderr),
                format!("{USAGE}\nextract_program: error: {expected_error}\n"),
                "args={args:?}"
            );
        }

        // A runtime error (missing descriptor file) exits 1 with `<class>: <words>`
        // on stderr and nothing on stdout.
        let missing = std::env::var_os("TEST_TMPDIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("missing_extract_descriptor.binpb");
        let descriptor_arg = format!("--descriptor={}", missing.display());
        let output = run_proc(&[
            b"--gds=g.gds",
            b"--config=c.binpb",
            b"--magic=m",
            b"--extraction=o.binpb",
            descriptor_arg.as_bytes(),
            b"--spice-card-format=s.binpb",
            b"--pdk-root=/tmp",
        ]);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            output.stdout.is_empty(),
            "stdout={:?}",
            String::from_utf8_lossy(&output.stdout)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.starts_with("FileNotFoundError: "), "{stderr:?}");
    }

    #[test]
    fn a_unit_of_length_that_is_none_is_refused_before_any_tool_runs() {
        // The netlists' unit of length, which the passives' sizes are read
        // in (sizes.rs): none of 0, below it or not finite, refused after
        // the cards' facts are read.
        use std::process::Command;

        let binary =
            std::env::var_os("EXTRACT_PROGRAM").expect("EXTRACT_PROGRAM set by BUILD.bazel");
        let dir = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let descriptor = dir.join("unit_descriptor.binpb");
        std::fs::write(&descriptor, b"").expect("written");
        for (name, unit) in [
            ("zero", 0.0),
            ("negative", -1e-6),
            ("infinite", f64::INFINITY),
        ] {
            let cards = dir.join(format!("{name}_spice_card_format.binpb"));
            let given = CardFormat {
                length_unit_m: unit,
                ..Default::default()
            };
            std::fs::write(&cards, given.encode_to_vec()).expect("written");
            let output = Command::new(&binary)
                .args([
                    "--gds=g.gds",
                    "--config=c.binpb",
                    "--magic=m",
                    "--extraction=o.binpb",
                ])
                .arg(format!("--descriptor={}", descriptor.display()))
                .arg(format!("--spice-card-format={}", cards.display()))
                .arg("--pdk-root=/tmp")
                .output()
                .expect("spawn extract_program");
            assert_eq!(output.status.code(), Some(1), "{name}");
            assert!(output.stdout.is_empty(), "{name}");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.starts_with("refused: the netlists' unit of length is "),
                "{name}: {stderr:?}"
            );
            assert!(
                stderr.contains("where it is a length above 0"),
                "{name}: {stderr:?}"
            );
        }
    }

    #[test]
    fn a_plate_past_64_bits_and_a_cell_that_places_itself_are_refused_in_their_words() {
        // The old turned_test.py's `BoundaryTest.test_each_refusal`, its rows
        // of `standing`'s OverflowError and RecursionError, as this program
        // writes them: turned_test.py's library, the pair's cell, which turns
        // C1 a quarter, placed in `two` as X1, turned a quarter, and as X2,
        // upright, at the last nm of 64 bits; and the same library whose top
        // places itself, X2 at 100 um.
        use buffa::MessageField;
        use cell_rust_proto::ledare::{Cell, Geometry, Placement, Rect, Shape, TurnedDevice, cell};
        use std::process::Command;

        let rect = |x0, y0, x1, y1| Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        };
        let plate = |r: Rect| Shape {
            layer: "capm".to_owned(),
            rect: MessageField::some(r),
            net: "a".to_owned(),
            ..Default::default()
        };
        let placed = |name: &str, x: i64, rotation: i32, cell: &str| Placement {
            name: name.to_owned(),
            cell: cell.to_owned(),
            x,
            rotation,
            ..Default::default()
        };
        let geometry_cell = |name: &str, geometry: Geometry| Cell {
            name: name.to_owned(),
            body: Some(cell::Body::Geometry(Box::new(geometry))),
            ..Default::default()
        };
        let library = |x2: i64, looped: bool| {
            let c1 = rect(0, 0, 8000, 5000);
            let pair = geometry_cell(
                "pair",
                Geometry {
                    shapes: vec![plate(c1.clone()), plate(rect(10_000, 0, 15_000, 8000))],
                    turned: vec![
                        TurnedDevice {
                            device: "C1".to_owned(),
                            rotation: 90,
                            plates: vec![c1],
                            ..Default::default()
                        },
                        TurnedDevice {
                            device: "R1".to_owned(),
                            rotation: 270,
                            mirror: true,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            );
            let mut placements = vec![placed("X1", 0, 90, "pair"), placed("X2", x2, 0, "pair")];
            if looped {
                placements.push(placed("X9", 0, 0, "two"));
            }
            let two = geometry_cell(
                "two",
                Geometry {
                    placements,
                    ..Default::default()
                },
            );
            Cells {
                top: "two".to_owned(),
                pdk: "gf180mcuD".to_owned(),
                cells: vec![pair, two],
                ..Default::default()
            }
        };
        let binary =
            std::env::var_os("EXTRACT_PROGRAM").expect("EXTRACT_PROGRAM set by BUILD.bazel");
        let manifest =
            std::env::var_os("GF180MCUD_MANIFEST").expect("GF180MCUD_MANIFEST set by BUILD.bazel");
        let manifest_arg = format!("--pdk-manifest={}", Path::new(&manifest).display());
        let config = std::env::var_os("GF180MCUD_EXTRACTION")
            .expect("GF180MCUD_EXTRACTION set by BUILD.bazel");
        let config_arg = format!("--config={}", Path::new(&config).display());
        let dir = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        for (name, cells, words) in [
            (
                "far",
                library(i64::MAX, false),
                "OverflowError: a plate stands at (9223372036854775807, 0, \
                 9223372036854783807, 5000), past the 64 bits of a length in nm\n",
            ),
            (
                "looped",
                library(100_000, true),
                "RecursionError: cell two places itself\n",
            ),
        ] {
            let path = dir.join(format!("{name}_cells.binpb"));
            std::fs::write(&path, cells.encode_to_vec()).expect("write the cells");
            let output = Command::new(&binary)
                .args([
                    "--gds=g.gds",
                    "--magic=m",
                    "--extraction=o.binpb",
                    &manifest_arg,
                    &config_arg,
                ])
                .arg(format!("--cells={}", path.display()))
                .output()
                .expect("spawn extract_program");
            assert_eq!(output.status.code(), Some(1), "{name}");
            assert!(output.stdout.is_empty(), "{name}");
            assert_eq!(String::from_utf8_lossy(&output.stderr), words, "{name}");
        }
    }

    #[test]
    fn a_configuration_of_no_magicrc_or_none_at_all_is_refused_in_its_words() {
        // The PDK's descriptor read first, then the tool's configuration,
        // before any tool runs.
        use std::process::Command;

        let binary =
            std::env::var_os("EXTRACT_PROGRAM").expect("EXTRACT_PROGRAM set by BUILD.bazel");
        let manifest =
            std::env::var_os("GF180MCUD_MANIFEST").expect("GF180MCUD_MANIFEST set by BUILD.bazel");
        let dir = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let empty = dir.join("empty_extraction.binpb");
        std::fs::write(&empty, ExtractionConfig::default().encode_to_vec()).expect("written");
        let garbled = dir.join("garbled_extraction.binpb");
        std::fs::write(&garbled, b"\xff\xff").expect("written");
        let missing = dir.join("missing_extraction.binpb");
        for (config, words) in [
            (
                &empty,
                format!(
                    "ValueError: {}: the extraction tool's configuration names no magicrc\n",
                    empty.display()
                ),
            ),
            (
                &garbled,
                format!(
                    "google.protobuf.message.DecodeError: {}: ",
                    garbled.display()
                ),
            ),
            (&missing, "FileNotFoundError: ".to_string()),
        ] {
            let output = Command::new(&binary)
                .args(["--gds=g.gds", "--magic=m", "--extraction=o.binpb"])
                .arg(format!("--pdk-manifest={}", Path::new(&manifest).display()))
                .arg(format!("--config={}", config.display()))
                .output()
                .expect("spawn extract_program");
            assert_eq!(output.status.code(), Some(1), "{config:?}");
            assert!(output.stdout.is_empty(), "{config:?}");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(stderr.starts_with(&words), "{stderr:?} after {words:?}");
        }
    }

    #[test]
    fn a_configuration_s_magicrc_outside_the_pdk_root_is_refused_in_its_words() {
        // The configuration names the PDK's files under its root, which the
        // tool's files bring into the action: an absolute path, or one
        // through `..`, would name a file that Bazel doesn't track. Refused
        // after the descriptor is read and before any tool runs.
        use std::process::Command;

        let binary =
            std::env::var_os("EXTRACT_PROGRAM").expect("EXTRACT_PROGRAM set by BUILD.bazel");
        let manifest =
            std::env::var_os("GF180MCUD_MANIFEST").expect("GF180MCUD_MANIFEST set by BUILD.bazel");
        let dir = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        for (name, magicrc, why) in [
            (
                "absolute",
                "/etc/magicrc",
                "by an absolute path, '/etc/magicrc'",
            ),
            (
                "parent",
                "../magicrc",
                "by a path through '..', '../magicrc'",
            ),
            (
                "inner",
                "gf180mcuD/libs.tech/../../outside/magicrc",
                "by a path through '..', 'gf180mcuD/libs.tech/../../outside/magicrc'",
            ),
        ] {
            let config = dir.join(format!("{name}_extraction.binpb"));
            let given = ExtractionConfig {
                magicrc: magicrc.to_string(),
                ..Default::default()
            };
            std::fs::write(&config, given.encode_to_vec()).expect("written");
            let output = Command::new(&binary)
                .args(["--gds=g.gds", "--magic=m", "--extraction=o.binpb"])
                .arg(format!("--pdk-manifest={}", Path::new(&manifest).display()))
                .arg(format!("--config={}", config.display()))
                .output()
                .expect("spawn extract_program");
            assert_eq!(output.status.code(), Some(1), "{name}");
            assert!(output.stdout.is_empty(), "{name}");
            assert_eq!(
                String::from_utf8_lossy(&output.stderr),
                format!(
                    "ValueError: {}: the extraction tool's configuration names its magicrc {why}, \
                     where it names the PDK's files under the PDK's root\n",
                    config.display()
                ),
                "{name}"
            );
        }
    }
}
