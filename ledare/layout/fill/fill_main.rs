//! Fills a block's layout, as its layout drew it, with its PDK's fill, and
//! gives its box the marks that keep a chip's fill off it (fill.rs), as
//! fill_layout.py does, of its arguments:
//!
//!     fill_program --drawn=<path> --cells=<path> --circuit=<path>
//!         --pdk=gf180mcuD --klayout=<strmrun> --magic=<path> --gds=<out.gds>
//!
//! The PDK's descriptor and files are in its runfiles, as the Python's are:
//! `ledare/pdk/<pdk>.binpb`, and its root, the directory of
//! `<family>/PDK_ROOT`. Where the fill fails, the generators' logs are
//! printed, each after its path, and then the fill's words, and the status
//! is 1.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::Message;
use cell_rust_proto::ledare::Library as Cells;
use circuit_rust_proto::ledare::Package;
use fill::{FillError, Places, Tools};
use pdk_rust_proto::ledare::Pdk;

/// The arguments, by name, each given once as `--name=value`.
fn arguments() -> Result<BTreeMap<String, String>, String> {
    let names = [
        "drawn", "cells", "circuit", "pdk", "klayout", "magic", "gds",
    ];
    let mut found = BTreeMap::new();
    for argument in std::env::args().skip(1) {
        let Some((name, value)) = argument.strip_prefix("--").and_then(|a| a.split_once('='))
        else {
            return Err(format!("unrecognized argument: {argument}"));
        };
        if !names.contains(&name) {
            return Err(format!("unrecognized argument: --{name}"));
        }
        found.insert(name.to_string(), value.to_string());
    }
    for name in names {
        if !found.contains_key(name) {
            return Err(format!("the following argument is required: --{name}"));
        }
    }
    Ok(found)
}

/// The file of the runfiles at `path`, a path under their root.
fn runfile(path: &str) -> Result<PathBuf, String> {
    let files = runfiles::Runfiles::create().map_err(|error| format!("no runfiles: {error}"))?;
    match runfiles::rlocation!(files, path) {
        Some(found) if found.exists() => Ok(found),
        _ => Err(format!(
            "{path} is not in the runfiles; is the PDK a dependency?"
        )),
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{path}: {error}"))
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

fn run() -> Result<(), String> {
    let given = arguments()?;
    let descriptor = runfile(&format!("_main/ledare/pdk/{}.binpb", given["pdk"]))?;
    let bytes =
        std::fs::read(&descriptor).map_err(|error| format!("{}: {error}", descriptor.display()))?;
    let pdk = Pdk::decode_from_slice(&bytes)
        .map_err(|error| format!("the descriptor of {}: {error}", given["pdk"]))?;
    // Absolute, as Python's runfiles give it, not resolved: the tools run
    // in directories of their own.
    let pdk_root = eda::absolute(
        runfile(&format!("{}/PDK_ROOT", pdk.family))?
            .parent()
            .ok_or("the PDK's root has no directory")?,
    );
    let cells = Cells::decode_from_slice(&read(&given["cells"])?)
        .map_err(|error| format!("{}: {error}", given["cells"]))?;
    let package = Package::decode_from_slice(&read(&given["circuit"])?)
        .map_err(|error| format!("{}: {error}", given["circuit"]))?;
    let planned = fill::plans(&cells, &package, pdk.verification.fill.mirrored)
        .map_err(|error| error.to_string())?;
    // Not resolved: the wrappers find their tools in their runfiles, next
    // to them.
    let tools = Tools {
        klayout: eda::absolute(Path::new(&given["klayout"])),
        magic: eda::absolute(Path::new(&given["magic"])),
    };
    let drawn_path = std::fs::canonicalize(&given["drawn"])
        .map_err(|error| format!("{}: {error}", given["drawn"]))?;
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
            std::fs::write(&out, bytes).map_err(|error| format!("{}: {error}", out.display()))
        }
        Err(FillError(words)) => {
            for log in logs(&temporary) {
                let text =
                    String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default()).into_owned();
                eprintln!("{}:\n{text}", log.display());
            }
            Err(format!("FillError: {words}"))
        }
    };
    let _ = std::fs::remove_dir_all(&temporary);
    outcome
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(words) => {
            eprintln!("{words}");
            ExitCode::FAILURE
        }
    }
}
