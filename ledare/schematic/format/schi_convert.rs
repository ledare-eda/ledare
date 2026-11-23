//! Converts a legacy ASCII `drawing` `.schi` file into a valid geometry `.schi`
//! starting point (proposals/schematic_geometry.md, "Porting").
//!
//! ```text
//! schi_convert --script=<block.schi> [--name=<path>]
//!     --descriptors=<descriptor set> --message=<parameters message>
//!     --parameters=<parameters.binpb>
//!     [--child=<field>=<schematic_circuit.binpb> ...]
//!     [--child-symbol=<field>=<symbol.binpb> ...]
//!     [--output=<out.schi>]
//! ```
//!
//! Writes the converted canonical `.schi` text to `--output` (or stdout) and
//! exits 0; prints schematic diagnostics to stderr and exits 1; prints input
//! errors to stderr and exits 2.

use std::collections::BTreeMap;
use std::io::Write;
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use circuit_rust_proto::ledare::Package;
use schematic_format::{Inputs, Symbol, convert};

const REQUIRED_FLAGS: &[&str] = &["--script", "--descriptors", "--message", "--parameters"];
const OPTIONAL_FLAGS: &[&str] = &["--name", "--output"];

struct Args {
    flags: BTreeMap<&'static str, String>,
    children: BTreeMap<String, String>,
    child_symbols: BTreeMap<String, String>,
}

impl Args {
    fn get(&self, flag: &str) -> &str {
        &self.flags[flag]
    }

    fn opt(&self, flag: &str) -> Option<&str> {
        self.flags.get(flag).map(String::as_str)
    }
}

fn args() -> Result<Args, String> {
    let mut flags = BTreeMap::new();
    let mut children = BTreeMap::new();
    let mut child_symbols = BTreeMap::new();
    for arg in std::env::args().skip(1) {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        if flag == "--child" {
            let Some((field, path)) = value.split_once('=') else {
                return Err(format!(
                    "{arg}: not --child=<field>=<schematic_circuit.binpb>"
                ));
            };
            if children
                .insert(field.to_string(), path.to_string())
                .is_some()
            {
                return Err(format!("--child gives the child `{field}` twice"));
            }
            continue;
        }
        if flag == "--child-symbol" {
            let Some((field, path)) = value.split_once('=') else {
                return Err(format!("{arg}: not --child-symbol=<field>=<symbol.binpb>"));
            };
            if child_symbols
                .insert(field.to_string(), path.to_string())
                .is_some()
            {
                return Err(format!("--child-symbol gives the child `{field}` twice"));
            }
            continue;
        }
        let known = REQUIRED_FLAGS
            .iter()
            .chain(OPTIONAL_FLAGS.iter())
            .find(|known| **known == flag);
        let Some(known) = known else {
            return Err(format!("{flag} is no flag of schi_convert"));
        };
        if flags.insert(*known, value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    if let Some(missing) = REQUIRED_FLAGS
        .iter()
        .find(|flag| !flags.contains_key(**flag))
    {
        return Err(format!("{missing} is required"));
    }
    Ok(Args {
        flags,
        children,
        child_symbols,
    })
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("schi_convert: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let args = args()?;
    let descriptors = args.get("--descriptors");
    let pool = Arc::new(
        DescriptorPool::decode(&read_file(descriptors)?)
            .map_err(|e| format!("{descriptors}: {e}"))?,
    );
    let message = args.get("--message");
    let mut parameters = DynamicMessage::new_by_name(pool, message)
        .ok_or_else(|| format!("{descriptors}: the descriptor set has no {message}"))?;
    let path = args.get("--parameters");
    parameters
        .merge(&read_file(path)?)
        .map_err(|e| format!("{path}: {e}"))?;
    let mut children = BTreeMap::new();
    for (field, path) in &args.children {
        let package =
            Package::decode_from_slice(&read_file(path)?).map_err(|e| format!("{path}: {e}"))?;
        children.insert(field.clone(), package);
    }
    let mut child_symbols = BTreeMap::new();
    for (field, path) in &args.child_symbols {
        let symbol =
            Symbol::decode_from_slice(&read_file(path)?).map_err(|e| format!("{path}: {e}"))?;
        child_symbols.insert(field.clone(), symbol);
    }
    let file = args.get("--script");
    let text = String::from_utf8(read_file(file)?).map_err(|e| format!("{file}: {e}"))?;
    let name = args.opt("--name").unwrap_or(file);
    let inputs = Inputs::new(name, text, parameters, &children)?.with_child_symbols(child_symbols);
    match convert(&inputs) {
        Ok(converted) => {
            if let Some(output) = args.opt("--output") {
                std::fs::write(output, converted.as_bytes())
                    .map_err(|e| format!("{output}: {e}"))?;
            } else {
                std::io::stdout()
                    .write_all(converted.as_bytes())
                    .map_err(|e| format!("stdout: {e}"))?;
            }
            Ok(true)
        }
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                eprint!("{}", diagnostic.render(name, inputs.text()));
            }
            Ok(false)
        }
    }
}
