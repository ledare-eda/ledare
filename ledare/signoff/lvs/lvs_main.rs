//! LVS's program, of a block's `:<block>_<pdk>_lvs_report` action
//! (ledare/layout/layout.bzl's `layout_lvs`), which lvs.py was
//! (proposals/layout_in_rust.md, step 11a):
//!
//!     lvs_program report --gds=<path> --spice=<path>
//!         (--pdk=<pdk> | --descriptor=<path>) --magic=<path> --netgen=<path>
//!         --report=<lvs_report.binpb> --netgen_report=<path>
//!         [--workdir=<path>]
//!     lvs_program extract --gds=<path> (--pdk=<pdk> | --descriptor=<path>)
//!         --magic=<path> --workdir=<path>
//!
//! `report` compares the top cell of the GDS with the subcircuit of its
//! name in the netlist `--spice` (lvs.rs's `lvs_report`) and writes the
//! LvsReport, binary, and netgen's report, whether or not the layout
//! matches: it fails only where a tool does. `extract` writes Magic's
//! netlist of the top cell for LVS, `extracted.spice` in its working
//! directory, which tests read (lvs.rs's `extract`). The tools run in
//! `--workdir`, which is kept, as a sweep and the tests give it, each
//! tool's log there; else, as the action runs it, in a temporary directory
//! of the owner's alone, removed after, whose logs it prints where a tool
//! fails, as errors name them. The GDS and the netlist are resolved as
//! Python's `Path.resolve` resolves them; a path is given a tool as its
//! bytes, and a script whose paths' bytes aren't UTF-8 refused as Python
//! refused to write it.
//!
//! The PDK's descriptor is the file `--descriptor`, as a sweep and the
//! tests give the one that they hold, or `--pdk`'s in its runfiles,
//! `ledare/pdk/<pdk>.binpb`, as the action gives it; its files are in the
//! runfiles, found as a Python program finds its own (`eda::Runfiles`), its
//! root the directory of `<family>/PDK_ROOT`. What it fails with it
//! writes to stderr, `<class>: <words>`, the class by its traceback's name,
//! and exits 1, for ledare/signoff/programs.py to raise again; a command
//! line that it doesn't read, its usage, exiting 2.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use buffa::Message;
use eda::{Failure, Raised};
use lvs::Tools;
use pdk_rust_proto::ledare::Pdk;

/// The program's own path in its runfiles, by which it tells its runfiles
/// from a caller's.
const OWN: &str = "_main/ledare/signoff/lvs/lvs_program";

/// eda.py's ToolError, as a traceback names it.
const TOOL_ERROR: &str = "ledare.layout.eda.ToolError";

const USAGE: &str = "usage: lvs_program report --gds GDS --spice SPICE (--pdk PDK | \
                     --descriptor DESCRIPTOR) --magic MAGIC --netgen NETGEN --report REPORT \
                     --netgen_report NETGEN_REPORT [--workdir WORKDIR]\n       lvs_program \
                     extract --gds GDS (--pdk PDK | --descriptor DESCRIPTOR) --magic MAGIC \
                     --workdir WORKDIR";

/// A command and its options, each given once, by name.
#[derive(Debug, PartialEq)]
struct Arguments {
    command: &'static str,
    options: BTreeMap<&'static str, OsString>,
}

/// What each command takes: its options, and of them those it requires.
fn takes(
    command: &str,
) -> Option<(
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
)> {
    match command {
        "report" => Some((
            "report",
            &[
                "gds",
                "spice",
                "pdk",
                "descriptor",
                "magic",
                "netgen",
                "report",
                "netgen_report",
                "workdir",
            ],
            &["gds", "spice", "magic", "netgen", "report", "netgen_report"],
        )),
        "extract" => Some((
            "extract",
            &["gds", "pdk", "descriptor", "magic", "workdir"],
            &["gds", "magic", "workdir"],
        )),
        _ => None,
    }
}

/// The command and the options of `argv`, each `--name=value` or `--name
/// value`, a value any bytes; why not, in argparse's words.
fn arguments(argv: &[OsString]) -> Result<Arguments, String> {
    let mut given = argv.iter();
    let Some(first) = given.next() else {
        return Err("the following arguments are required: command".to_string());
    };
    let Some((command, known, required)) = first.to_str().and_then(takes) else {
        return Err(format!(
            "argument command: invalid choice: {} (choose from 'report', 'extract')",
            python_format::repr(&first.to_string_lossy())
        ));
    };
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
            .and_then(|name| known.iter().find(|known| known.as_bytes() == name))
            .ok_or_else(|| format!("unrecognized arguments: {}", String::from_utf8_lossy(bytes)))?;
        options.insert(*option, value);
    }
    let missing: Vec<String> = required
        .iter()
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
        (false, false) => {
            return Err("one of the arguments --pdk --descriptor is required".to_string());
        }
        (true, true) => {
            return Err("argument --descriptor: not allowed with argument --pdk".to_string());
        }
        _ => {}
    }
    Ok(Arguments { command, options })
}

/// Why the program stopped: a tool, what Python raised, or another's
/// words, with the logs to print before them.
enum Stop {
    Failed(Failure),
    Other(String),
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Stop {
        Stop::Failed(failure)
    }
}

impl From<Raised> for Stop {
    fn from(raised: Raised) -> Stop {
        Stop::Failed(Failure::Raised(raised))
    }
}

/// The file of the runfiles at `path`, a path under their root, where one
/// is there; else the FileNotFoundError that pdk.py raised.
fn runfile(files: &eda::Runfiles, path: &str) -> Result<PathBuf, Stop> {
    match files.rlocation(path) {
        Some(found) if found.exists() => Ok(found),
        _ => Err(Stop::from(Raised {
            class: "FileNotFoundError",
            words: format!("{path} is not in the runfiles; is the PDK a dependency?"),
        })),
    }
}

/// Where the tools run: `--workdir`, kept, or a temporary directory of the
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

/// Where the tools run: `--workdir`, as Python's `Path` keeps it; else a
/// new temporary directory, made at once of the owner's alone, mode 0700,
/// as `tempfile.mkdtemp` makes it, a name that is taken tried again.
fn workdir(given: Option<&OsString>) -> Result<Workdir, Raised> {
    if let Some(path) = given {
        return Ok(Workdir {
            path: eda::pathlib(path),
            temporary: false,
        });
    }
    use std::os::unix::fs::DirBuilderExt;
    let root = std::env::temp_dir();
    let mut tried = 0u32;
    loop {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path =
            eda::absolute(&root.join(format!("ledare_lvs_{}_{stamp}_{tried}", std::process::id())));
        match std::fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => {
                return Ok(Workdir {
                    path,
                    temporary: true,
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && tried < 100 => {
                tried += 1;
            }
            Err(error) => return Err(eda::os_raised(&error, &path)),
        }
    }
}

fn run(given: &Arguments) -> Result<(), Stop> {
    let files = eda::Runfiles::of_program(OWN).map_err(Stop::Other)?;
    let descriptor = match (given.options.get("descriptor"), given.options.get("pdk")) {
        (Some(path), _) => PathBuf::from(path),
        (None, Some(name)) => runfile(
            &files,
            &format!("_main/ledare/pdk/{}.binpb", eda::fs_str(name)),
        )?,
        (None, None) => unreachable!("the arguments require one"),
    };
    let bytes = std::fs::read(&descriptor).map_err(|error| eda::os_raised(&error, &descriptor))?;
    let pdk = Pdk::decode_from_slice(&bytes).map_err(|error| {
        Stop::Other(format!(
            "the descriptor {}: {error}",
            eda::fs_str(descriptor.as_os_str())
        ))
    })?;
    // As pdk.py's `root` gives it, the directory of a file of the
    // runfiles, under their tree where they are a directory.
    let pdk_root = runfile(&files, &format!("{}/PDK_ROOT", pdk.family))?
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| Stop::Other("the PDK's root has no directory".to_string()))?;
    // Not resolved: the wrappers find their tools in their runfiles, next
    // to them.
    let path = |name: &str| {
        given
            .options
            .get(name)
            .map(|value| Path::new(value.as_os_str()))
    };
    let tools = Tools {
        magic: eda::absolute(path("magic").expect("required")),
        netgen: path("netgen").map(eda::absolute).unwrap_or_default(),
        runfiles: files.variables().to_vec(),
        pdk_root,
    };
    // A GDS whose path's bytes aren't UTF-8 is kept as it is given, as
    // the Python that a sweep and the tests ran kept it (lvs_check.py's),
    // so that its script is refused on that path, as Python refused to
    // write it, though a link resolves it to one that is.
    let named = path("gds").expect("required");
    let gds = if named.to_str().is_some() {
        eda::resolve(named)?
    } else {
        eda::pathlib(named.as_os_str())
    };
    let place = workdir(given.options.get("workdir"))?;
    if given.command == "extract" {
        lvs::extract(&tools, &pdk, &gds, &place.path).map_err(|failure| logged(failure, &place))?;
        return Ok(());
    }
    let spice = eda::resolve(path("spice").expect("required"))?;
    let report = lvs::lvs_report(&tools, &pdk, &gds, &spice, &place.path)
        .map_err(|failure| logged(failure, &place))?;
    let netgen_report = path("netgen_report").expect("required");
    let written = place.path.join("lvs.report");
    let text = std::fs::read(&written).map_err(|error| eda::os_raised(&error, &written))?;
    std::fs::write(netgen_report, text).map_err(|error| eda::os_raised(&error, netgen_report))?;
    let out = path("report").expect("required");
    std::fs::write(out, report.encode_to_vec()).map_err(|error| eda::os_raised(&error, out))?;
    Ok(())
}

/// `failure`, after the logs of a temporary directory's tools, as lvs.py
/// printed them where a tool failed, as the errors name them and the
/// directory goes: each read as Python read it, so that a log that isn't
/// UTF-8 is its UnicodeDecodeError, after those before it.
fn logged(failure: Failure, place: &Workdir) -> Stop {
    if place.temporary && matches!(failure, Failure::Tool(_)) {
        for log in ["magic.log", "netgen.log", "lvs.report"] {
            let path = place.path.join(log);
            if path.exists() {
                match eda::read_text(&path) {
                    Ok(text) => eprint!("{text}"),
                    Err(raised) => return Stop::from(raised),
                }
            }
        }
    }
    Stop::Failed(failure)
}

fn main() {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let given = match arguments(&argv) {
        Ok(given) => given,
        Err(usage) => {
            eprintln!("{USAGE}");
            eprintln!("lvs_program: error: {usage}");
            std::process::exit(2);
        }
    };
    if let Err(stop) = run(&given) {
        match stop {
            Stop::Failed(Failure::Tool(error)) => eprintln!("{TOOL_ERROR}: {error}"),
            Stop::Failed(Failure::Raised(raised)) => eprintln!("{raised}"),
            Stop::Other(words) => eprintln!("{words}"),
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn given(words: &[&[u8]]) -> Result<Arguments, String> {
        arguments(
            &words
                .iter()
                .map(|word| OsString::from_vec(word.to_vec()))
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn a_command_takes_its_options_as_the_system_gave_them() {
        let found = given(&[
            b"extract",
            b"--gds=bad-\xff.gds",
            b"--pdk",
            b"sky130A",
            b"--magic=m",
            b"--workdir=w",
        ])
        .expect("read");
        assert_eq!(found.command, "extract");
        assert_eq!(found.options["gds"].as_bytes(), b"bad-\xff.gds");
        assert_eq!(found.options["pdk"], "sky130A");
        assert_eq!(
            given(&[b"extract", b"--gds=g", b"--pdk=p", b"--magic=m"]),
            Err("the following arguments are required: --workdir".to_string())
        );
        assert_eq!(
            given(&[b"report", b"--gds=g", b"--pdk=p"]),
            Err(
                "the following arguments are required: --spice, --magic, --netgen, --report, \
                 --netgen_report"
                    .to_string()
            )
        );
        assert_eq!(
            given(&[b"extract", b"--gds=g", b"--magic=m", b"--workdir=w"]),
            Err("one of the arguments --pdk --descriptor is required".to_string())
        );
        assert_eq!(
            given(&[
                b"extract",
                b"--gds=g",
                b"--magic=m",
                b"--workdir=w",
                b"--pdk=p",
                b"--descriptor=d"
            ]),
            Err("argument --descriptor: not allowed with argument --pdk".to_string())
        );
        let found = given(&[
            b"extract",
            b"--gds=g",
            b"--magic=m",
            b"--workdir=w",
            b"--descriptor=d.binpb",
        ])
        .expect("read");
        assert_eq!(found.options["descriptor"], "d.binpb");
        assert_eq!(
            given(&[b"extract", b"--spice=s"]),
            Err("unrecognized arguments: --spice=s".to_string())
        );
        assert_eq!(
            given(&[b"extract", b"--gds", b"--pdk=p"]),
            Err("argument --gds: expected one argument".to_string())
        );
        assert_eq!(
            given(&[b"compare"]),
            Err(
                "argument command: invalid choice: 'compare' (choose from 'report', 'extract')"
                    .to_string()
            )
        );
        assert_eq!(
            given(&[]),
            Err("the following arguments are required: command".to_string())
        );
    }
}
