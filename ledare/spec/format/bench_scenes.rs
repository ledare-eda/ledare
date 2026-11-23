//! Checks every geometry fixture's picture in a `.bench` file against a block's
//! circuit (and optional symbol) and writes `<out-dir>/<fixture>.scene.binpb`
//! for each geometry fixture (proposals/schematic_geometry.md, Step 7).
//!
//! ```text
//! bench_scenes --bench=<file.bench> --circuit=<schematic_circuit.binpb>
//!     [--symbol=<symbol.binpb>] --out-dir=<dir> [--name=<source_path>]
//! ```
//!
//! Legacy ASCII `drawing` fixtures are skipped; if a bench contains only ASCII
//! fixtures, `--out-dir` is created if absent, no scene files are written, and
//! the tool exits 0. Input reading, validation, and encoding happen in memory
//! before `--out-dir` is touched, so input or validation failures leave
//! `--out-dir` untouched. Filesystem write failures can leave partial output,
//! and existing files in `--out-dir` are not removed (including when a legacy
//! ASCII-only bench writes zero scenes), so callers should pass a fresh empty
//! directory for a clean output tree.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use schematic_geometry::symbol_proto::Symbol;
use spec_format::{fixture_scene, read_bench};

const REQUIRED_FLAGS: &[&str] = &["--bench", "--circuit", "--out-dir"];
const OPTIONAL_FLAGS: &[&str] = &["--symbol", "--name"];

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("bench_scenes: {error}");
            ExitCode::from(2)
        }
    }
}

fn read_bytes(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn run() -> Result<bool, String> {
    let mut flags: BTreeMap<&'static str, String> = BTreeMap::new();
    for arg in std::env::args().skip(1) {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        let known = REQUIRED_FLAGS
            .iter()
            .chain(OPTIONAL_FLAGS.iter())
            .find(|known| **known == flag);
        let Some(known) = known else {
            return Err(format!("{flag} is no flag of bench_scenes"));
        };
        if flags.insert(*known, value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    for required in REQUIRED_FLAGS {
        if !flags.contains_key(*required) {
            return Err(format!("{required} is required"));
        }
    }

    let out_dir = Path::new(&flags["--out-dir"]);

    let bench_path = &flags["--bench"];
    let text =
        String::from_utf8(read_bytes(bench_path)?).map_err(|e| format!("{bench_path}: {e}"))?;
    let name = flags
        .get("--name")
        .map(String::as_str)
        .unwrap_or(bench_path.as_str());
    let circuit_path = &flags["--circuit"];
    let package = Package::decode_from_slice(&read_bytes(circuit_path)?)
        .map_err(|e| format!("{circuit_path}: {e}"))?;
    let symbol = match flags.get("--symbol") {
        Some(path) => Some(
            Symbol::decode_from_slice(&read_bytes(path)?).map_err(|e| format!("{path}: {e}"))?,
        ),
        None => None,
    };

    let bench = match read_bench(&text) {
        Ok(bench) => bench,
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                eprint!("{}", diagnostic.render(name, &text));
            }
            return Ok(false);
        }
    };

    let mut had_errors = false;
    let mut staged: Vec<(String, Vec<u8>)> = Vec::new();
    let mut notes_to_print: Vec<String> = Vec::new();
    for fixture in &bench.fixtures {
        if fixture.drawing.is_set() {
            continue;
        }
        match fixture_scene(fixture, name, &package, symbol.as_ref()) {
            Ok(resolved) => {
                for note in &resolved.scene.notes {
                    let at = note
                        .source
                        .as_option()
                        .filter(|s| s.line > 0)
                        .map(|s| format!("{name}:{}:{}: ", s.line, s.column))
                        .unwrap_or_else(|| format!("{name}: "));
                    notes_to_print.push(format!("{at}note ({}): {}", fixture.name, note.message));
                }
                staged.push((
                    format!("{}.scene.binpb", fixture.name),
                    resolved.scene.encode_to_vec(),
                ));
            }
            Err(diagnostics) => {
                had_errors = true;
                for diagnostic in diagnostics {
                    eprint!("{}", diagnostic.render(name, &text));
                }
            }
        }
    }
    if had_errors {
        return Ok(false);
    }
    for note in notes_to_print {
        eprintln!("{note}");
    }
    std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    for (file_name, bytes) in &staged {
        let path = out_dir.join(file_name);
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(true)
}
