// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! LVS's program, of a block's `:<block>_<pdk>_lvs_report` action
//! (ledare/layout/layout.bzl's `layout_lvs`), which lvs.py was
//! (proposals/done/layout_in_rust.md, step 11a):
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
//! and exits 1, for ledare/signoff/programs.py to raise again. Its command
//! line is read by the sign-off programs' parser (`signoff_command`): each
//! option exactly `--option=value`, once, a path as the system gives it and
//! the PDK's name UTF-8 and not empty, and `--pdk` or `--descriptor`, one; a line that it
//! doesn't read ends it with its usage and why, `lvs_program ...: error:
//! ...`, and status 2.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use buffa::Message;
use eda::{Failure, Raised};
use lvs::Tools;
use pdk_rust_proto::ledare::Pdk;
use signoff_command::{Arguments, Help, Option_, Program, Refused, Stored, Style, parse_with};

/// The program's path in Ledare's repository, by which it tells its runfiles
/// from a caller's.
const OWN: &str = "ledare/signoff/lvs/lvs_program";

/// eda.py's ToolError, as a traceback names it.
const TOOL_ERROR: &str = "ledare.layout.eda.ToolError";

/// The program's commands and their options.
const LVS: Program = Program {
    commands: &["report", "extract"],
    options,
};

/// No help; each option once.
const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

/// `command`'s options, the PDK's name a text and the rest paths:
/// `report`'s the GDS and the netlist, the PDK by its name or its
/// descriptor's file, the tools, the reports and the working directory;
/// `extract`'s the GDS, the PDK, Magic and the working directory, required.
fn options(command: &str) -> Vec<Option_> {
    let path = |name: &'static str, required: bool| Option_::stored(name, required).path();
    let pdk = || Option_::stored("--pdk", false).nonempty().one_of("pdk");
    if command == "extract" {
        return vec![
            path("--gds", true),
            pdk(),
            path("--descriptor", false).one_of("pdk"),
            path("--magic", true),
            path("--workdir", true),
        ];
    }
    vec![
        path("--gds", true),
        path("--spice", true),
        pdk(),
        path("--descriptor", false).one_of("pdk"),
        path("--magic", true),
        path("--netgen", true),
        path("--report", true),
        path("--netgen_report", true),
        path("--workdir", false),
    ]
}

/// The command line `argv` (`signoff_command`), of one of `--pdk` and
/// `--descriptor`; why not, as the program refuses it.
fn arguments(argv: &[OsString]) -> Result<Arguments, Refused> {
    parse_with("lvs_program", LVS, STYLE, argv)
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
/// new temporary directory of the owner's alone, as `tempfile.mkdtemp`
/// makes it (eda.rs's `temporary_directory`).
fn workdir(given: Option<&OsStr>) -> Result<Workdir, Raised> {
    if let Some(path) = given {
        return Ok(Workdir {
            path: eda::pathlib(path),
            temporary: false,
        });
    }
    Ok(Workdir {
        path: eda::temporary_directory(&std::env::temp_dir(), "ledare_lvs")?,
        temporary: true,
    })
}

fn run(given: &Arguments) -> Result<(), Stop> {
    let files = eda::Runfiles::of_program(OWN).map_err(Stop::Other)?;
    let descriptor = match (given.path("--descriptor"), given.path("--pdk")) {
        (Some(path), _) => PathBuf::from(path),
        (None, Some(name)) => runfile(
            &files,
            &ledare_runfiles::own_path(&format!("ledare/pdk/{}.binpb", eda::fs_str(name))),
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
    let path = |name: &str| given.path(name).map(Path::new);
    let tools = Tools {
        magic: eda::absolute(path("--magic").expect("required")),
        netgen: path("--netgen").map(eda::absolute).unwrap_or_default(),
        runfiles: files.variables().to_vec(),
        pdk_root,
    };
    // A GDS whose path's bytes aren't UTF-8 is kept as given so Magic's Tcl
    // script refuses it on that path, even when a symlink leads to a UTF-8
    // path.
    let named = path("--gds").expect("required");
    let gds = if named.to_str().is_some() {
        eda::resolve(named)?
    } else {
        eda::pathlib(named.as_os_str())
    };
    let place = workdir(given.path("--workdir"))?;
    if given.command == "extract" {
        lvs::extract(&tools, &pdk, &gds, &place.path).map_err(|failure| logged(failure, &place))?;
        return Ok(());
    }
    let spice = eda::resolve(path("--spice").expect("required"))?;
    let report = lvs::lvs_report(&tools, &pdk, &gds, &spice, &place.path)
        .map_err(|failure| logged(failure, &place))?;
    let netgen_report = path("--netgen_report").expect("required");
    let written = place.path.join("lvs.report");
    let text = std::fs::read(&written).map_err(|error| eda::os_raised(&error, &written))?;
    std::fs::write(netgen_report, text).map_err(|error| eda::os_raised(&error, netgen_report))?;
    let out = path("--report").expect("required");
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
        Err(refused) => {
            eprint!("{}", refused.printed());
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
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    fn given(words: &[&[u8]]) -> Result<Arguments, String> {
        arguments(
            &words
                .iter()
                .map(|word| OsString::from_vec(word.to_vec()))
                .collect::<Vec<_>>(),
        )
        .map_err(|refused| refused.printed())
    }

    const EXTRACT: &str = "usage: lvs_program extract --gds=GDS (--pdk=PDK | \
                           --descriptor=DESCRIPTOR) --magic=MAGIC --workdir=WORKDIR\n";
    const REPORT: &str = "usage: lvs_program report --gds=GDS --spice=SPICE (--pdk=PDK | \
                          --descriptor=DESCRIPTOR) --magic=MAGIC --netgen=NETGEN \
                          --report=REPORT --netgen_report=NETGEN_REPORT [--workdir=WORKDIR]\n";
    const MAIN: &str = "usage: lvs_program {report,extract} ...\n";

    #[test]
    fn a_command_takes_its_options_as_the_system_gave_them() {
        let found = given(&[
            b"extract",
            b"--gds=bad-\xff.gds",
            b"--pdk=sky130A",
            b"--magic=m",
            b"--workdir=w",
        ])
        .expect("read");
        assert_eq!(found.command, "extract");
        assert_eq!(found.path("--gds").unwrap().as_bytes(), b"bad-\xff.gds");
        assert_eq!(found.one("--pdk"), "sky130A");
        let found = given(&[
            b"extract",
            b"--gds=g",
            b"--magic=m",
            b"--workdir=w",
            b"--descriptor=d.binpb",
        ])
        .expect("read");
        assert_eq!(found.path("--descriptor").unwrap(), "d.binpb");
    }

    #[test]
    fn a_command_line_that_it_doesnt_read_is_refused_in_two_lines() {
        let cases: [(&[&[u8]], String); 12] = [
            (
                &[b"extract", b"--gds=g", b"--pdk=p", b"--magic=m"],
                format!("{EXTRACT}lvs_program extract: error: missing --workdir\n"),
            ),
            (
                &[b"report", b"--gds=g", b"--pdk=p"],
                format!(
                    "{REPORT}lvs_program report: error: missing --spice, --magic, --netgen, \
                     --report, --netgen_report\n"
                ),
            ),
            (
                &[b"extract", b"--gds=g", b"--magic=m", b"--workdir=w"],
                format!("{EXTRACT}lvs_program extract: error: missing --pdk or --descriptor\n"),
            ),
            (
                &[
                    b"extract",
                    b"--gds=g",
                    b"--magic=m",
                    b"--workdir=w",
                    b"--pdk=p",
                    b"--descriptor=d",
                ],
                format!(
                    "{EXTRACT}lvs_program extract: error: give one of --pdk and --descriptor, \
                     not both\n"
                ),
            ),
            (
                &[b"extract", b"--spice=s"],
                format!("{EXTRACT}lvs_program extract: error: unexpected option \"--spice\"\n"),
            ),
            (
                &[b"extract", b"--gds", b"g", b"--pdk=p"],
                format!("{EXTRACT}lvs_program extract: error: --gds requires --gds=<value>\n"),
            ),
            (
                &[b"extract", b"--gds=a", b"--gds=b"],
                format!("{EXTRACT}lvs_program extract: error: --gds given twice\n"),
            ),
            (
                &[
                    b"extract",
                    b"--gds=g",
                    b"--magic=m",
                    b"--workdir=w",
                    b"--pdk=",
                ],
                format!(
                    "{EXTRACT}lvs_program extract: error: --pdk is empty: give --pdk=<value>\n"
                ),
            ),
            (
                &[b"extract", b"--pdk=\xff"],
                format!("{EXTRACT}lvs_program extract: error: --pdk=\"\u{fffd}\" isn't UTF-8\n"),
            ),
            (
                &[b"report", b"-h"],
                format!("{REPORT}lvs_program report: error: unexpected option \"-h\"\n"),
            ),
            (
                &[b"compare"],
                format!(
                    "{MAIN}lvs_program: error: unknown command \"compare\": expected report, \
                     extract\n"
                ),
            ),
            (
                &[],
                format!("{MAIN}lvs_program: error: missing command: expected report, extract\n"),
            ),
        ];
        for (argv, words) in cases {
            assert_eq!(given(argv).unwrap_err(), words, "{argv:?}");
        }
    }
}
