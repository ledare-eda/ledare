//! The host of procedural layouts (proposals/done/procedural_layouts.md, "The
//! crate and its program"): evaluates a layout script in one variant of its
//! block and writes what Stick's first three steps write of a diagram: the
//! rows' declarations, a binary `ledare.rows.Declarations`; the statements
//! that the rows draw by, the parameters' first, a binary
//! `ledare.Statements`; the rows placed, a binary `ledare.rows.Rows`; and
//! the `Expanded`, a binary `ledare.stick.Expanded`, and the outputs as
//! text (`describe`); and exits 0. Where the script fails, it writes
//! nothing, prints each error at its place on stdout and exits 1; where its
//! inputs don't read, it says so on stderr and exits 2.
//!
//! Usage:
//!
//! ```text
//! script_layout --script=<layout.stk.star> --name=<the path that places name>
//!     --descriptors=<descriptor set> --parameters-text=<parameters.txtpb>
//!     --parameters=<parameters.binpb> --circuit=<schematic_circuit.binpb>
//!     --pdk-descriptor=<pdk descriptor.binpb>
//!     --declarations=<out> --rows-statements=<out> --rows=<out>
//!     --expanded=<out> --text=<out> [--cells=<a child's cells.binpb> ...]
//! ```
//!
//! `--name`, `blocks/x/x.stk.star`, is the path that the script's places
//! and errors give. `--descriptors` is the descriptor set of the block's
//! protos, by which `--parameters` decodes, as the message that the head of
//! `--parameters-text` names (`# proto-message:`), as the build writes a
//! block's parameters. `--circuit` is the circuit from the block's
//! schematic, a binary `ledare.Package`, and `--pdk-descriptor` the PDK's
//! descriptor, binary. Each `--cells`, given once for each child, none for
//! a leaf, is a binary `ledare.Library`, the cells that a child's own layout
//! drew, which the script's rows of cells place, as Stick's rows step,
//! place_rows, is given them.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk;
use procedural_layout::{Inputs, describe, run};

/// The flags, each given once.
const FLAGS: &[&str] = &[
    "--script",
    "--name",
    "--descriptors",
    "--parameters-text",
    "--parameters",
    "--circuit",
    "--pdk-descriptor",
    "--declarations",
    "--rows-statements",
    "--rows",
    "--expanded",
    "--text",
];

/// The flag given once for each child, in the order given.
const CELLS: &str = "--cells";

/// Each flag's value, by its flag, every one of [`FLAGS`] once; and the
/// values of [`CELLS`], in the order given.
type Flags = (BTreeMap<&'static str, String>, Vec<String>);

fn flags() -> Result<Flags, String> {
    let mut flags = BTreeMap::new();
    let mut cells = Vec::new();
    for arg in std::env::args().skip(1) {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        if flag == CELLS {
            cells.push(value.to_string());
            continue;
        }
        let Some(known) = FLAGS.iter().find(|known| **known == flag) else {
            return Err(format!("{flag} is no flag of script_layout"));
        };
        if flags.insert(*known, value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    if let Some(missing) = FLAGS.iter().find(|flag| !flags.contains_key(**flag)) {
        return Err(format!("{missing} is required"));
    }
    Ok((flags, cells))
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn decoded<M: Message + Default>(path: &str) -> Result<M, String> {
    M::decode_from_slice(&read_file(path)?).map_err(|e| format!("{path}: {e}"))
}

fn text_of(path: &str) -> Result<String, String> {
    String::from_utf8(read_file(path)?).map_err(|e| format!("{path}: {e}"))
}

fn main() -> ExitCode {
    match main_run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("script_layout: {error}");
            ExitCode::from(2)
        }
    }
}

fn main_run() -> Result<bool, String> {
    let (flags, cells) = flags()?;
    let flag = |name: &str| flags[name].as_str();
    let text_path = flag("--parameters-text");
    let message = stated_parameters::message_of(&text_of(text_path)?, text_path)?;
    let descriptors = flag("--descriptors");
    let pool = Arc::new(
        DescriptorPool::decode(&read_file(descriptors)?)
            .map_err(|e| format!("{descriptors}: {e}"))?,
    );
    let mut parameters = DynamicMessage::new_by_name(pool, &message)
        .ok_or_else(|| format!("{descriptors}: the descriptor set has no {message}"))?;
    let path = flag("--parameters");
    parameters
        .merge(&read_file(path)?)
        .map_err(|e| format!("{path}: {e}"))?;
    let package: Package = decoded(flag("--circuit"))?;
    let pdk: Pdk = decoded(flag("--pdk-descriptor"))?;
    let text = text_of(flag("--script"))?;
    let name = flag("--name");
    let cells = cells
        .iter()
        .map(|path| decoded(path))
        .collect::<Result<Vec<Library>, String>>()?;
    let inputs = Inputs::new(name, text, parameters, package, pdk)?.with_cells(cells);
    match run(&inputs) {
        Ok(outputs) => {
            let file = name.rsplit('/').next().unwrap_or(name);
            let written = [
                ("--declarations", outputs.declarations.encode_to_vec()),
                ("--rows-statements", outputs.statements.encode_to_vec()),
                ("--rows", outputs.rows.encode_to_vec()),
                ("--expanded", outputs.expanded.encode_to_vec()),
                (
                    "--text",
                    describe(&outputs, file, inputs.text()).into_bytes(),
                ),
            ];
            for (output, bytes) in written {
                let path = flag(output);
                std::fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))?;
            }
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
