//! Writes the flat copy of a GDS that the extraction gives Magic
//! (extraction::flat), for the parity with extraction.py's `_flat`
//! (flat_parity.py):
//!
//!     flat_probe --gds=<path> --descriptor=<pdk.binpb> --nets=(yes|no)
//!         --out=<flat.gds>
//!
//! The GDS is named in a failure by its path as given. Where the
//! flattening fails, its words, and the status is 1.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::process::ExitCode;

use buffa::Message;
use extraction::flat;
use pdk_rust_proto::ledare::Pdk;

fn arguments(
    given: impl IntoIterator<Item = OsString>,
) -> Result<BTreeMap<String, OsString>, String> {
    let mut found = BTreeMap::new();
    for argument in given {
        let bytes = argument.as_bytes();
        let Some((name, value)) = (bytes.strip_prefix(b"--")).and_then(|rest| {
            rest.iter()
                .position(|&b| b == b'=')
                .map(|at| rest.split_at(at))
        }) else {
            return Err(format!(
                "unrecognized argument: {}",
                argument.to_string_lossy()
            ));
        };
        let name = String::from_utf8_lossy(name).into_owned();
        found.insert(name, std::ffi::OsStr::from_bytes(&value[1..]).to_owned());
    }
    for name in ["gds", "descriptor", "nets", "out"] {
        if !found.contains_key(name) {
            return Err(format!("the following argument is required: --{name}"));
        }
    }
    Ok(found)
}

fn run() -> Result<(), String> {
    let given = arguments(std::env::args_os().skip(1))?;
    let read = |name: &str| {
        std::fs::read(&given[name]).map_err(|e| format!("{}: {e}", given[name].to_string_lossy()))
    };
    let pdk = Pdk::decode_from_slice(&read("descriptor")?).map_err(|e| e.to_string())?;
    let bytes = read("gds")?;
    let nets = match given["nets"].as_bytes() {
        b"yes" => true,
        b"no" => false,
        _ => return Err("--nets is yes or no".to_string()),
    };
    let name = eda::fs_str(&given["gds"]);
    let fill = flat::fill_layers(&pdk).map_err(|e| e.to_string())?;
    let pins = if nets {
        flat::pin_layers(&pdk)
    } else {
        Default::default()
    };
    let written = flat::flat(&bytes, &name, nets, &pins, &fill)
        .map_err(|e| e.to_string())?
        .write()
        .map_err(|e| e.to_string())?;
    std::fs::write(&given["out"], written).map_err(|e| e.to_string())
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
