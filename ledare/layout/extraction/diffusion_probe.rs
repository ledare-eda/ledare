//! Each transistor's diffusion, as the crate figures it (diffusions.rs),
//! for the parity with extraction.py's `_diffusions`
//! (ledare/layout/diffusion_parity.py) and the test that holds it to the
//! fingers' SA and SB (ledare/layout/extraction_fingers_test.py):
//!
//!     diffusion_probe (--flat=<flat.gds> | --layout=<gds>)
//!         --descriptor=<pdk.binpb> --points=<file> --out=<file>
//!
//! `--flat` is a flat copy of a layout, as the extraction writes one;
//! `--layout` a layout, which the probe flattens itself, without the nets'
//! labels or the fill's layers, as extraction.py's `_flat` did of
//! `nets=False`.
//!
//! `--points` holds a transistor a line, its name and its point, `<name> <x>
//! <y>`, in nm; `--out` gets a transistor a line, `<name> <nrd> <nrs> <sa>
//! <sb> <estimated> <beyond>`, each float as Python's repr writes it, and
//! `True` or `False`. Where the figures fail, their words, and the status
//! is 1.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::os::unix::ffi::OsStrExt;
use std::process::ExitCode;

use buffa::Message;
use extraction::diffusions::{self, Failure};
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
    for name in ["descriptor", "points", "out"] {
        if !found.contains_key(name) {
            return Err(format!("the following argument is required: --{name}"));
        }
    }
    if found.contains_key("flat") == found.contains_key("layout") {
        return Err("one of the arguments --flat --layout is required".to_string());
    }
    Ok(found)
}

fn run() -> Result<(), String> {
    let given = arguments(std::env::args_os().skip(1))?;
    let read = |name: &str| {
        std::fs::read(&given[name]).map_err(|e| format!("{}: {e}", given[name].to_string_lossy()))
    };
    let pdk = Pdk::decode_from_slice(&read("descriptor")?).map_err(|e| e.to_string())?;
    let library = if given.contains_key("flat") {
        gds::read(&read("flat")?).map_err(|e| e.to_string())?
    } else {
        let name = given["layout"].to_string_lossy();
        extraction::flat::flat(
            &read("layout")?,
            &name,
            false,
            &Default::default(),
            &Default::default(),
        )
        .map_err(|e| e.to_string())?
    };
    let points_text = String::from_utf8(read("points")?).map_err(|e| e.to_string())?;
    let mut points = Vec::new();
    for line in points_text.lines().filter(|line| !line.is_empty()) {
        let words: Vec<&str> = line.split(' ').collect();
        let [name, x, y] = words[..] else {
            return Err(format!("not a point: {line}"));
        };
        let number = |w: &str| w.parse::<i64>().map_err(|e| format!("{line}: {e}"));
        points.push((name.to_string(), number(x)?, number(y)?));
    }
    let failed = |failure: Failure| match failure {
        Failure::Tool(words) => format!("ToolError: {words}"),
        Failure::Raised(class, words) => format!("{class}: {words}"),
    };
    let layers = diffusions::diffusion_layers(&pdk).map_err(failed)?;
    let source = given
        .get("flat")
        .or_else(|| given.get("layout"))
        .expect("one of them");
    let shapes =
        diffusions::shapes(&library, &layers, &source.to_string_lossy()).map_err(failed)?;
    let found = diffusions::diffusions(&shapes, &points).map_err(failed)?;
    let mut written = String::new();
    for (name, d) in found {
        let truth = if d.estimated { "True" } else { "False" };
        let _ = writeln!(
            written,
            "{name} {} {} {} {} {truth} {}",
            python_format::float_repr(d.nrd),
            python_format::float_repr(d.nrs),
            d.sa_nm,
            d.sb_nm,
            python_format::float_repr(d.beyond)
        );
    }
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
