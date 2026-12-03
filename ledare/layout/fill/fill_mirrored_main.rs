// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Counts the top cell's own fill polygons when its fill is mirrored across its
//! drawn box's middle row as well as across its axis, against mirroring across
//! its axis alone (fill.rs's `count_mirrored`, fill_mirrored.proto): a separate
//! build action (`LedareFillMirrored`, ledare/layout/layout.bzl) consumed only
//! by the sign-off report. If the axis-only comparison run fails, the program
//! still exits 0 and writes a record with the top cell's actual counts beside
//! `comparison_error`, so a measurement failure can never block the filled GDS,
//! extraction, DRC, LVS or sign-off; input and record faults stay errors.
//!
//!     fill_mirrored_program --drawn=<path> --filled=<path> --cells=<path>
//!         --circuit=<path> (--pdk=gf180mcuD | --descriptor=<path>)
//!         --klayout=<strmrun> --magic=<path> --mirrored=<out.binpb>
//!         [--workdir=<path>]
//!
//! Where the top cell's plan does not mirror its fill across the middle row,
//! writes an empty `FillMirrored` (0 bytes) immediately without reading either
//! GDS or running any generator.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::Message;
use cell_rust_proto::ledare::Library as Cells;
use circuit_rust_proto::ledare::Package;
use fill::{Failure, FillError, Places, Tools};
use fill_mirrored_rust_proto::ledare::fill::FillMirrored;
use pdk_rust_proto::ledare::Pdk;

/// The program's path in Ledare's repository, by which it tells its runfiles
/// from a caller's.
const OWN: &str = "ledare/layout/fill/fill_mirrored_program";

/// The arguments of `given`, the program's but its own path, by name, each
/// given once as `--name=value`, each value as the system gave it.
fn arguments(
    given: impl IntoIterator<Item = OsString>,
) -> Result<BTreeMap<String, OsString>, String> {
    let names = [
        "drawn", "filled", "cells", "circuit", "klayout", "magic", "mirrored",
    ];
    let optional = ["pdk", "descriptor", "workdir"];
    let mut found = BTreeMap::new();
    for argument in given {
        let bytes = argument.as_bytes();
        let parted = (bytes.strip_prefix(b"--")).and_then(|rest| {
            rest.iter()
                .position(|&b| b == b'=')
                .map(|at| rest.split_at(at))
        });
        let Some((name, value)) = parted else {
            return Err(format!(
                "unrecognized argument: {}",
                argument.to_string_lossy()
            ));
        };
        let name = String::from_utf8_lossy(name).into_owned();
        if !names.contains(&name.as_str()) && !optional.contains(&name.as_str()) {
            return Err(format!("unrecognized argument: --{name}"));
        }
        found.insert(name, OsStr::from_bytes(&value[1..]).to_owned());
    }
    for name in names {
        if !found.contains_key(name) {
            return Err(format!("the following argument is required: --{name}"));
        }
    }
    if found.contains_key("pdk") == found.contains_key("descriptor") {
        return Err(
            "one of the arguments --pdk and --descriptor is required, not both".to_string(),
        );
    }
    Ok(found)
}

/// Why the program stopped: the fill's own words, what Python raised, or
/// another's.
enum Stop {
    Fill(FillError),
    Raised(eda::Raised),
    Other(String),
}

impl From<String> for Stop {
    fn from(words: String) -> Stop {
        Stop::Other(words)
    }
}

/// The file of the runfiles at `path`, a path under their root, where one
/// is there; else the FileNotFoundError that pdk.py raised.
fn runfile(files: &eda::Runfiles, path: &str) -> Result<PathBuf, Stop> {
    match files.rlocation(path) {
        Some(found) if found.exists() => Ok(found),
        _ => Err(Stop::Raised(eda::Raised {
            class: "FileNotFoundError",
            words: format!("{path} is not in the runfiles; is the PDK a dependency?"),
        })),
    }
}

fn read(path: &OsStr) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{}: {error}", Path::new(path).display()))
}

/// Every generator log (`*.log`) anywhere under `workdir`, in sorted path
/// order (including nested `<workdir>/axis/band/*.log` and
/// `<workdir>/axis/beyond/*.log`).
fn logs(workdir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![workdir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "log") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn write_file(given: &OsStr, bytes: &[u8]) -> Result<(), Stop> {
    let out = eda::absolute(Path::new(given));
    std::fs::write(&out, bytes).map_err(|error| Stop::Other(format!("{}: {error}", out.display())))
}

fn write_stderr(message: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr().lock(), "{message}");
}

fn run() -> Result<(), Stop> {
    let given = arguments(std::env::args_os().skip(1))?;
    let files = eda::Runfiles::of_program(OWN)?;
    let pdk = match (given.get("pdk"), given.get("descriptor")) {
        (Some(name), _) => {
            let name = name.to_string_lossy().into_owned();
            let path = ledare_runfiles::own_path(&format!("ledare/pdk/{name}.binpb"));
            let descriptor = runfile(&files, &path)?;
            Pdk::decode_from_slice(&read(descriptor.as_os_str())?)
                .map_err(|error| format!("the descriptor of {name}: {error}"))?
        }
        (None, Some(file)) => Pdk::decode_from_slice(&read(file)?)
            .map_err(|error| format!("{}: {error}", Path::new(file).display()))?,
        (None, None) => unreachable!("`arguments` gives one"),
    };
    let cells = Cells::decode_from_slice(&read(&given["cells"])?)
        .map_err(|error| format!("{}: {error}", Path::new(&given["cells"]).display()))?;
    let package = Package::decode_from_slice(&read(&given["circuit"])?)
        .map_err(|error| format!("{}: {error}", Path::new(&given["circuit"]).display()))?;
    let planned =
        fill::plans(&cells, &package, pdk.verification.fill.mirrored).map_err(Stop::Fill)?;
    // Unflagged top cell: write an empty record without reading either GDS or
    // spawning a generator.
    if !planned.get(&cells.top).is_some_and(|p| p.across_middle) {
        return write_file(&given["mirrored"], &FillMirrored::default().encode_to_vec());
    }
    let pdk_root = runfile(&files, &format!("{}/PDK_ROOT", pdk.family))?
        .parent()
        .ok_or("the PDK's root has no directory".to_string())?
        .to_path_buf();
    let tools = Tools {
        klayout: eda::absolute(Path::new(&given["klayout"])),
        magic: eda::absolute(Path::new(&given["magic"])),
    };
    let drawn_path = std::fs::canonicalize(&given["drawn"])
        .map_err(|error| format!("{}: {error}", Path::new(&given["drawn"]).display()))?;
    let filled_path = std::fs::canonicalize(&given["filled"])
        .map_err(|error| format!("{}: {error}", Path::new(&given["filled"]).display()))?;
    let drawn = read(&given["drawn"])?;
    let filled = read(&given["filled"])?;
    let (workdir, kept) = match given.get("workdir") {
        Some(given) => (eda::absolute(Path::new(given)), true),
        None => (
            eda::temporary_directory(&std::env::temp_dir(), "ledare_fill_mirrored")
                .map_err(Stop::Raised)?,
            false,
        ),
    };
    let places = Places {
        workdir: workdir.clone(),
        pdk_root,
        runfiles: files.variables().to_vec(),
    };
    let counted = fill::count_mirrored(
        &drawn,
        &filled,
        &drawn_path.display().to_string(),
        &filled_path.display().to_string(),
        &pdk,
        &tools,
        &planned,
        &places,
    );
    let outcome = match counted {
        Ok(counted) => {
            if !counted.mirrored.comparison_error.is_empty() {
                if let Some(detail) = &counted.diagnostic {
                    write_stderr(&format!("FillError: {detail}"));
                }
                for log in logs(&workdir) {
                    let text = String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default())
                        .into_owned();
                    write_stderr(&format!("{}:\n{text}", log.display()));
                }
            }
            write_file(&given["mirrored"], &counted.mirrored.encode_to_vec())
        }
        Err(Failure::Fill(error)) => {
            for log in logs(&workdir).into_iter().filter(|_| !kept) {
                let text =
                    String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default()).into_owned();
                write_stderr(&format!("{}:\n{text}", log.display()));
            }
            Err(Stop::Fill(error))
        }
        Err(Failure::Raised(raised)) => Err(Stop::Raised(raised)),
    };
    if !kept && let Err(error) = std::fs::remove_dir_all(&workdir) {
        write_stderr(&format!(
            "fill_mirrored_program: failed to remove {}: {error}",
            workdir.display()
        ));
    }
    outcome
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(stop) => {
            match stop {
                Stop::Fill(FillError(words)) => write_stderr(&format!("FillError: {words}")),
                Stop::Raised(raised) => write_stderr(&format!("{raised}")),
                Stop::Other(words) => write_stderr(&words),
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn an_argument_is_read_as_the_system_gave_it() {
        let given =
            |words: &[&[u8]]| arguments(words.iter().map(|w| OsString::from_vec(w.to_vec())));
        let all: Vec<Vec<u8>> = [
            "filled", "cells", "circuit", "pdk", "klayout", "magic", "mirrored",
        ]
        .iter()
        .map(|name| format!("--{name}=x").into_bytes())
        .chain([b"--drawn=bad-\xff.gds".to_vec()])
        .collect();
        let refs: Vec<&[u8]> = all.iter().map(Vec::as_slice).collect();
        let found = given(&refs).expect("read");
        assert_eq!(found["drawn"].as_bytes(), b"bad-\xff.gds");
        assert_eq!(
            given(&refs[..7]),
            Err("the following argument is required: --drawn".to_string())
        );
        assert_eq!(
            given(&[b"--other=1"]),
            Err("unrecognized argument: --other".to_string())
        );
        let mut by_file: Vec<&[u8]> = refs
            .iter()
            .filter(|r| !r.starts_with(b"--pdk"))
            .copied()
            .collect();
        by_file.extend([b"--descriptor=d.binpb".as_slice(), b"--workdir=w"]);
        let found = given(&by_file).expect("read");
        assert_eq!(found["descriptor"].as_bytes(), b"d.binpb");
        assert_eq!(found["workdir"].as_bytes(), b"w");
        let refused =
            Err("one of the arguments --pdk and --descriptor is required, not both".to_string());
        assert_eq!(given(&by_file[..by_file.len() - 2]), refused);
        let mut both = refs.clone();
        both.push(b"--descriptor=d.binpb");
        assert_eq!(given(&both), refused);
    }
}
