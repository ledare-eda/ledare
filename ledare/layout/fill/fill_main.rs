//! Fills a block's layout, as its layout drew it, with its PDK's fill, and
//! gives its box the marks that keep a chip's fill off it (fill.rs), as
//! fill_layout.py does, of its arguments:
//!
//!     fill_program --drawn=<path> --cells=<path> --circuit=<path>
//!         --pdk=gf180mcuD --klayout=<strmrun> --magic=<path> --gds=<out.gds>
//!
//! The PDK's descriptor and files are in its runfiles, found as a Python
//! program finds its own (`eda::Runfiles`): `ledare/pdk/<pdk>.binpb`, and
//! its root, the directory of `<family>/PDK_ROOT`. Where the fill fails,
//! the generators' logs are printed, each after its path, and then the
//! fill's words; where Python raised, its class and words; and the status
//! is 1.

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

/// The program's own path in its runfiles, by which it tells its runfiles
/// from a caller's.
const OWN: &str = "_main/ledare/layout/fill/fill_program";

/// The arguments of `given`, the program's but its own path, by name, each
/// given once as `--name=value`, each value as the system gave it.
fn arguments(
    given: impl IntoIterator<Item = OsString>,
) -> Result<BTreeMap<String, OsString>, String> {
    let names = [
        "drawn", "cells", "circuit", "pdk", "klayout", "magic", "gds",
    ];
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
        if !names.contains(&name.as_str()) {
            return Err(format!("unrecognized argument: --{name}"));
        }
        found.insert(name, OsStr::from_bytes(&value[1..]).to_owned());
    }
    for name in names {
        if !found.contains_key(name) {
            return Err(format!("the following argument is required: --{name}"));
        }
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
/// in their paths' order, as fill_layout.py prints them.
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
    let pdk_name = given["pdk"].to_string_lossy().into_owned();
    let descriptor = runfile(&files, &format!("_main/ledare/pdk/{pdk_name}.binpb"))?;
    let bytes = read(descriptor.as_os_str())?;
    let pdk = Pdk::decode_from_slice(&bytes)
        .map_err(|error| format!("the descriptor of {pdk_name}: {error}"))?;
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
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let temporary = eda::absolute(
        &std::env::temp_dir().join(format!("ledare_fill_{}_{stamp}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&temporary);
    let places = Places {
        workdir: temporary.clone(),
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
    );
    let outcome = match filled {
        Ok(bytes) => {
            let out = eda::absolute(Path::new(&given["gds"]));
            std::fs::write(&out, bytes)
                .map_err(|error| Stop::Other(format!("{}: {error}", out.display())))
        }
        Err(Failure::Fill(error)) => {
            for log in logs(&temporary) {
                let text =
                    String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default()).into_owned();
                eprintln!("{}:\n{text}", log.display());
            }
            Err(Stop::Fill(error))
        }
        Err(Failure::Raised(raised)) => Err(Stop::Raised(raised)),
    };
    let _ = std::fs::remove_dir_all(&temporary);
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
    }
}
