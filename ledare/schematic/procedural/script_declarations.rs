//! The host of procedural schematics (proposals/done/procedural_schematics.md,
//! "The crate and its program (2b)"): evaluates a schematic script in one
//! variant of its block and writes its declarations, a binary
//! `ledare.procedural.Declarations`, and exits 0. Where the script fails, it
//! writes nothing, prints each error at its place on stdout and exits 1;
//! where its inputs don't read, it says so on stderr and exits 2.
//!
//! Usage:
//!
//! ```text
//! script_declarations --script=<script.schi.star> --name=<the path that places name>
//!     --descriptors=<descriptor set> --message=<parameters message's full name>
//!     --parameters=<parameters.binpb>
//!     [--child=<field>=<schematic_circuit.binpb> ...]
//!     --output=<declarations.binpb>
//! ```
//!
//! `--name`, `blocks/cdac/cdac.schi.star`, is the path that the script's places
//! and errors give, whose file's name without `.schi.star` names the module.
//! `--descriptors` and `--message` are the descriptor set of the block's
//! protos and the full name of its parameters message, by which
//! `--parameters` decodes. `--child` comes once for each field that the
//! block's BUILD names in `children`: that child's circuit from its
//! schematic, a binary `ledare.Package`.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use circuit_rust_proto::ledare::Package;
use procedural_schematic::{Inputs, declare};

/// The flags that are given once each.
const FLAGS: &[&str] = &[
    "--script",
    "--name",
    "--descriptors",
    "--message",
    "--parameters",
    "--output",
];

struct Args {
    flags: BTreeMap<&'static str, String>,
    children: BTreeMap<String, String>,
}

impl Args {
    fn get(&self, flag: &str) -> &str {
        &self.flags[flag]
    }
}

fn args() -> Result<Args, String> {
    let mut flags = BTreeMap::new();
    let mut children = BTreeMap::new();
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
        let Some(known) = FLAGS.iter().find(|known| **known == flag) else {
            return Err(format!("{flag} is no flag of script_declarations"));
        };
        if flags.insert(*known, value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    if let Some(missing) = FLAGS.iter().find(|flag| !flags.contains_key(**flag)) {
        return Err(format!("{missing} is required"));
    }
    Ok(Args { flags, children })
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("script_declarations: {error}");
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
    let script = args.get("--script");
    let text = String::from_utf8(read_file(script)?).map_err(|e| format!("{script}: {e}"))?;
    let name = args.get("--name");
    let inputs = Inputs::new(name, text, parameters, &children)?;
    match declare(&inputs) {
        Ok(declarations) => {
            let output = args.get("--output");
            std::fs::write(output, declarations.encode_to_vec())
                .map_err(|e| format!("{output}: {e}"))?;
            Ok(true)
        }
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                print!("{}", diagnostic.render(name, inputs.text()));
            }
            Ok(false)
        }
    }
}
