// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Fills a block's layout, as its layout drew it, with its PDK's fill, and
//! gives its box the marks that keep a chip's fill off it (fill.rs): the
//! layout's fill action (ledare/layout/layout.bzl), of its arguments:
//!
//!     fill_program --drawn=<path> --cells=<path> --circuit=<path>
//!         (--pdk=gf180mcuD | --descriptor=<path>) --klayout=<strmrun>
//!         --magic=<path> --gds=<out.gds> [--removed=<out.binpb>]
//!         [--mirrored=<out.binpb>] [--workdir=<path>]
//!
//! `--removed` is where it writes what each placement of a block's fill left
//! out (fill_removed.proto), in binary, as the action gives it; `--mirrored`
//! is where it writes the polygon counts of a layout whose fill is mirrored
//! across the middle row against across its axis alone (fill_mirrored.proto);
//! a sweep, which reads neither, gives neither.
//!
//! The PDK's descriptor is the file `--descriptor`, as a sweep gives the
//! one that it holds, or `--pdk`'s in the runfiles,
//! `ledare/pdk/<pdk>.binpb`, as the action gives it; the PDK's files are in
//! the runfiles, found as a Python program finds its own (`eda::Runfiles`),
//! its root the directory of `<family>/PDK_ROOT`. The generators run in
//! `--workdir`, which is kept, each generator's log there, as a sweep gives
//! it; else, as the action runs it, in a temporary directory of the owner's
//! alone (`eda::temporary_directory`), removed after, whose logs are
//! printed where the fill fails, each after its path.
//! Then, where the fill fails, its words; where Python raised, its class
//! and words; and the status is 1.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::Message;
use cell_rust_proto::ledare::Library as Cells;
use circuit_rust_proto::ledare::Package;
use fill::{Failure, FillError, Places, Tools};
use pdk_rust_proto::ledare::Pdk;

/// The program's path in Ledare's repository, by which it tells its runfiles
/// from a caller's.
const OWN: &str = "ledare/layout/fill/fill_program";

/// The arguments of `given`, the program's but its own path, by name, each
/// given once as `--name=value`, each value as the system gave it: the PDK
/// by its name or its descriptor's file, one of them, and a working
/// directory and the file of what the fill removed where they are given.
fn arguments(
    given: impl IntoIterator<Item = OsString>,
) -> Result<BTreeMap<String, OsString>, String> {
    let names = ["drawn", "cells", "circuit", "klayout", "magic", "gds"];
    let optional = ["pdk", "descriptor", "workdir", "removed", "mirrored"];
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

/// The generators' logs under `workdir`, each `<workdir>/<run>/<tool>.log`,
/// in their paths' order.
fn logs(workdir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for run in std::fs::read_dir(workdir).into_iter().flatten().flatten() {
        for log in std::fs::read_dir(run.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = log.path();
            if path.extension().is_some_and(|e| e == "log") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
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
    // As pdk.py's `root` gives it, the directory of a file of the
    // runfiles, under their tree where they are a directory.
    let pdk_root = runfile(&files, &format!("{}/PDK_ROOT", pdk.family))?
        .parent()
        .ok_or("the PDK's root has no directory".to_string())?
        .to_path_buf();
    let cells = Cells::decode_from_slice(&read(&given["cells"])?)
        .map_err(|error| format!("{}: {error}", Path::new(&given["cells"]).display()))?;
    let package = Package::decode_from_slice(&read(&given["circuit"])?)
        .map_err(|error| format!("{}: {error}", Path::new(&given["circuit"]).display()))?;
    let planned =
        fill::plans(&cells, &package, pdk.verification.fill.mirrored).map_err(Stop::Fill)?;
    // Not resolved: the wrappers find their tools in their runfiles, next
    // to them.
    let tools = Tools {
        klayout: eda::absolute(Path::new(&given["klayout"])),
        magic: eda::absolute(Path::new(&given["magic"])),
    };
    let drawn_path = std::fs::canonicalize(&given["drawn"])
        .map_err(|error| format!("{}: {error}", Path::new(&given["drawn"]).display()))?;
    let drawn = read(&given["drawn"])?;
    // The working directory given, kept; else a temporary one of the
    // owner's alone, as Python's `TemporaryDirectory` made it, removed.
    let (workdir, kept) = match given.get("workdir") {
        Some(given) => (eda::absolute(Path::new(given)), true),
        None => (
            eda::temporary_directory(&std::env::temp_dir(), "ledare_fill").map_err(Stop::Raised)?,
            false,
        ),
    };
    let places = Places {
        workdir: workdir.clone(),
        pdk_root,
        runfiles: files.variables().to_vec(),
    };
    let filled = fill::fill(
        &drawn,
        &drawn_path.display().to_string(),
        &pdk,
        &tools,
        &planned,
        &places,
        given.contains_key("mirrored"),
    );
    let write = |given: &OsStr, bytes: &[u8]| {
        let out = eda::absolute(Path::new(given));
        std::fs::write(&out, bytes)
            .map_err(|error| Stop::Other(format!("{}: {error}", out.display())))
    };
    let outcome = match filled {
        Ok(done) => write(&given["gds"], &done.gds)
            .and_then(|()| match given.get("removed") {
                Some(path) => write(path, &done.removed.encode_to_vec()),
                None => Ok(()),
            })
            .and_then(|()| match given.get("mirrored") {
                Some(path) => write(path, &done.mirrored.encode_to_vec()),
                None => Ok(()),
            }),
        Err(Failure::Fill(error)) => {
            for log in logs(&workdir).into_iter().filter(|_| !kept) {
                let text =
                    String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default()).into_owned();
                eprintln!("{}:\n{text}", log.display());
            }
            Err(Stop::Fill(error))
        }
        Err(Failure::Raised(raised)) => Err(Stop::Raised(raised)),
    };
    if !kept {
        let _ = std::fs::remove_dir_all(&workdir);
    }
    outcome
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(stop) => {
            match stop {
                Stop::Fill(FillError(words)) => eprintln!("FillError: {words}"),
                Stop::Raised(raised) => eprintln!("{raised}"),
                Stop::Other(words) => eprintln!("{words}"),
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
        let all: Vec<Vec<u8>> = ["cells", "circuit", "pdk", "klayout", "magic", "gds"]
            .iter()
            .map(|name| format!("--{name}=x").into_bytes())
            .chain([b"--drawn=bad-\xff.gds".to_vec()])
            .collect();
        let refs: Vec<&[u8]> = all.iter().map(Vec::as_slice).collect();
        let found = given(&refs).expect("read");
        assert_eq!(found["drawn"].as_bytes(), b"bad-\xff.gds");
        assert_eq!(
            given(&refs[..6]),
            Err("the following argument is required: --drawn".to_string())
        );
        assert_eq!(
            given(&[b"--other=1"]),
            Err("unrecognized argument: --other".to_string())
        );
        // The PDK by its descriptor's file instead, with a working directory;
        // by both, or neither, refused.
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
        // Where the action writes what the fill removed and the mirrored counts, as given.
        let mut removed = refs.clone();
        removed.push(b"--removed=r.binpb");
        removed.push(b"--mirrored=m.binpb");
        let with_records = given(&removed).expect("read");
        assert_eq!(with_records["removed"].as_bytes(), b"r.binpb");
        assert_eq!(with_records["mirrored"].as_bytes(), b"m.binpb");
        assert!(!found.contains_key("removed"));
        assert!(!found.contains_key("mirrored"));
    }
}
