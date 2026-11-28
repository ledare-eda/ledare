//! The extraction's program, which the layout's extraction action runs
//! (`LedareExtract`), and a sweep and the tests as a process
//! (ledare/layout/extraction_check.py; proposals/layout_in_rust.md, step
//! 11): a layout extracted with its parasitics, flat, with the net names of
//! its schematic (a binary Package), whose devices are the schematic's and
//! the dummies that the layout's cells report (a binary Library), each
//! transistor with its diffusion (extract.rs):
//!
//!     extract_program --gds=<path> [--cells=<path>] [--dummies=<path>]
//!         [--circuit=<path>] (--pdk=<pdk> | --descriptor=<path>)
//!         --magic=<path> --out=<extracted.spice> [--workdir=<path>]
//!
//! Without `--circuit`, the nets' names are checked against no schematic;
//! without `--cells`, the layout's cells turn no MIM capacitor. The dummies
//! are those that the cells of `--dummies` report, where it is given, a
//! Library as `--cells` is, else those of `--cells`', else none: a caller
//! that states the dummies apart from the cells, as verified.py's
//! `extract_verified` does, gives them so.
//!
//! The PDK's descriptor is the file `--descriptor`, or `--pdk`'s in the
//! runfiles, `ledare/pdk/<pdk>.binpb`; the PDK's files are in the
//! runfiles, found as a Python program finds its own (`eda::Runfiles`), its
//! root the directory of `<family>/PDK_ROOT`. Magic runs in `--workdir`,
//! which is kept; else in a temporary directory of the owner's alone,
//! removed after, whose logs it prints where a tool fails, as extract.py
//! printed them. The GDS is resolved as Python's `Path.resolve` resolves
//! it, and Magic's wrapper made absolute, not resolved. What it fails with
//! it writes to stderr, `<class>: <words>`, the class by its traceback's
//! name, and exits 1; a command line that it doesn't read, its usage,
//! exiting 2.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use buffa::Message;
use cell_rust_proto::ledare::Library as Cells;
use circuit_rust_proto::ledare::Package;
use extraction::extract::{self, Schematic, Stop, Tools};
use pdk_rust_proto::ledare::Pdk;

/// The program's own path in its runfiles, by which it tells its runfiles
/// from a caller's.
const OWN: &str = "_main/ledare/layout/extraction/extract_program";

/// eda.py's ToolError, as a traceback names it.
const TOOL_ERROR: &str = "ledare.layout.eda.ToolError";

const USAGE: &str = "usage: extract_program --gds GDS [--cells CELLS] [--dummies DUMMIES] \
                     [--circuit CIRCUIT] (--pdk PDK | --descriptor DESCRIPTOR) --magic MAGIC --out \
                     OUT [--workdir WORKDIR]";

const KNOWN: [&str; 9] = [
    "gds",
    "cells",
    "dummies",
    "circuit",
    "pdk",
    "descriptor",
    "magic",
    "out",
    "workdir",
];
const REQUIRED: [&str; 3] = ["gds", "magic", "out"];

/// The options of `argv`, each `--name=value` or `--name value`, a value
/// any bytes, each given once, by name; why not, in argparse's words.
fn arguments(argv: &[OsString]) -> Result<BTreeMap<&'static str, OsString>, String> {
    let mut given = argv.iter();
    let mut options = BTreeMap::new();
    while let Some(argument) = given.next() {
        let bytes = argument.as_bytes();
        let (name, value) = match bytes.iter().position(|&b| b == b'=') {
            Some(at) => (&bytes[..at], OsString::from_vec(bytes[at + 1..].to_vec())),
            None => {
                let value = given
                    .next()
                    .filter(|value| !value.as_bytes().starts_with(b"-"))
                    .ok_or_else(|| {
                        format!(
                            "argument {}: expected one argument",
                            String::from_utf8_lossy(bytes)
                        )
                    })?;
                (bytes, value.clone())
            }
        };
        let option = name
            .strip_prefix(b"--")
            .and_then(|name| KNOWN.iter().find(|known| known.as_bytes() == name))
            .ok_or_else(|| format!("unrecognized arguments: {}", String::from_utf8_lossy(bytes)))?;
        options.insert(*option, value);
    }
    let missing: Vec<String> = (REQUIRED.iter())
        .filter(|name| !options.contains_key(*name))
        .map(|name| format!("--{name}"))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "the following arguments are required: {}",
            missing.join(", ")
        ));
    }
    match (
        options.contains_key("pdk"),
        options.contains_key("descriptor"),
    ) {
        (false, false) => Err("one of the arguments --pdk --descriptor is required".to_string()),
        (true, true) => Err("argument --descriptor: not allowed with argument --pdk".to_string()),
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

/// The file of the runfiles at `path`, a path under their root, where one
/// is there; else the FileNotFoundError that pdk.py raised.
fn runfile(files: &eda::Runfiles, path: &str) -> Result<PathBuf, Stop> {
    match files.rlocation(path) {
        Some(found) if found.exists() => Ok(found),
        _ => Err(Stop::Raised(
            "FileNotFoundError".to_string(),
            format!("{path} is not in the runfiles; is the PDK a dependency?"),
        )),
    }
}

/// The bytes of the file at `path`, or what Python raised.
fn read(path: &Path) -> Result<Vec<u8>, Stop> {
    std::fs::read(path).map_err(|error| Stop::from(eda::os_raised(&error, path)))
}

/// A message of `bytes`, the file `path`'s, or the DecodeError's words.
fn decoded<M: Message>(bytes: &[u8], path: &Path) -> Result<M, Stop> {
    M::decode_from_slice(bytes).map_err(|error| {
        Stop::Raised(
            "google.protobuf.message.DecodeError".to_string(),
            format!("{}: {error}", eda::fs_str(path.as_os_str())),
        )
    })
}

fn run(given: &BTreeMap<&'static str, OsString>) -> Result<(), Stop> {
    let files = eda::Runfiles::of_program(OWN)
        .map_err(|words| Stop::Raised("refused".to_string(), words))?;
    let path = |name: &str| given.get(name).map(|value| Path::new(value.as_os_str()));
    let descriptor = match (path("descriptor"), given.get("pdk")) {
        (Some(file), _) => file.to_path_buf(),
        (None, Some(name)) => runfile(
            &files,
            &format!("_main/ledare/pdk/{}.binpb", eda::fs_str(name)),
        )?,
        (None, None) => unreachable!("the arguments require one"),
    };
    let pdk: Pdk = decoded(&read(&descriptor)?, &descriptor)?;
    let package: Option<Package> = match path("circuit") {
        Some(circuit) => Some(decoded(&read(circuit)?, circuit)?),
        None => None,
    };
    let cells: Cells = match path("cells") {
        Some(cells) => decoded(&read(cells)?, cells)?,
        None => Cells::default(),
    };
    // As pdk.py's `root` gives it, the directory of a file of the runfiles.
    let pdk_root = runfile(&files, &format!("{}/PDK_ROOT", pdk.family))?
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            Stop::Raised(
                "refused".to_string(),
                "the PDK's root has no directory".to_string(),
            )
        })?;
    // Not resolved: the wrapper finds Magic in its runfiles, next to it.
    let tools = Tools {
        magic: eda::absolute(path("magic").expect("required")),
        runfiles: files.variables().to_vec(),
        pdk_root,
    };
    let gds = eda::resolve(path("gds").expect("required"))?;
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
        Some(file) => extract::reported_dummies(&decoded::<Cells>(&read(file)?, file)?),
        None => extract::reported_dummies(&cells),
    };
    let schematic = Schematic {
        package: package.as_ref(),
        dummies,
        turned,
    };
    let place = match given.get("workdir") {
        Some(workdir) => Workdir {
            path: eda::pathlib(workdir),
            temporary: false,
        },
        None => Workdir {
            path: eda::temporary_directory(&std::env::temp_dir(), "ledare_extract")?,
            temporary: true,
        },
    };
    let netlist = extract::extract_parasitics(&tools, &pdk, &gds, &place.path, &schematic)
        .map_err(|stop| logged(stop, &place))?;
    let out = path("out").expect("required");
    std::fs::copy(&netlist, out).map_err(|error| eda::os_raised(&error, out))?;
    Ok(())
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

fn main() {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let given = match arguments(&argv) {
        Ok(given) => given,
        Err(usage) => {
            eprintln!("{USAGE}");
            eprintln!("extract_program: error: {usage}");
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

    fn given(words: &[&[u8]]) -> Result<BTreeMap<&'static str, OsString>, String> {
        arguments(
            &words
                .iter()
                .map(|word| OsString::from_vec(word.to_vec()))
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn its_options_are_read_as_the_system_gave_them() {
        let all: [&[u8]; 6] = [
            b"--gds=bad-\xff.gds",
            b"--cells=c",
            b"--circuit",
            b"p",
            b"--magic=m",
            b"--out=o",
        ];
        let mut with_pdk = all.to_vec();
        with_pdk.push(b"--pdk=sky130A");
        let found = given(&with_pdk).expect("read");
        assert_eq!(found["gds"].as_bytes(), b"bad-\xff.gds");
        assert_eq!(found["circuit"], "p");
        assert_eq!(
            given(&all),
            Err("one of the arguments --pdk --descriptor is required".to_string())
        );
        assert_eq!(
            given(&[b"--gds=g"]),
            Err("the following arguments are required: --magic, --out".to_string())
        );
        assert_eq!(
            given(&[b"--spice=s"]),
            Err("unrecognized arguments: --spice=s".to_string())
        );
        // The cells, the dummies and the circuit, each optional.
        let found = given(&[b"--gds=g", b"--magic=m", b"--out=o", b"--pdk=p"]).expect("read");
        assert!(
            ["cells", "dummies", "circuit"]
                .iter()
                .all(|name| !found.contains_key(name))
        );
        let found = given(&[
            b"--gds=g",
            b"--magic=m",
            b"--out=o",
            b"--pdk=p",
            b"--dummies=d",
        ])
        .expect("read");
        assert_eq!(found["dummies"], "d");
        let mut both = with_pdk.clone();
        both.push(b"--descriptor=d");
        assert_eq!(
            given(&both),
            Err("argument --descriptor: not allowed with argument --pdk".to_string())
        );
    }
}
