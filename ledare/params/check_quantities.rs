// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds a compiled file's quantities to their fields, as the loader holds a
//! block's parameters and requirements (`check_quantities`), and passes the
//! file on unchanged:
//!
//!     check_quantities --descriptor-set=<file> ... --message=<full name>
//!                      --source=<what to name> <in.binpb> <out.binpb>
//!
//! writes `out.binpb`, the bytes of `in.binpb` as they are, where each
//! quantity of the message, nested, repeated, in a map or an extension, has
//! its value and its unit, of its field's kind and dimension
//! (`quantity::of_dimension`); else prints what is wrong, naming `source`
//! and each field, and writes nothing. A rule whose file a spec reads by name
//! runs it (ledare/checked_quantities.bzl): a verification's process
//! gradients (`process()`) between the file's compilation and its readers,
//! which read the output, and a PDK's descriptor (`pdk()`) as a validation,
//! which every block that reads the PDK carries, as the descriptor keeps its
//! path.

use std::path::PathBuf;
use std::process::ExitCode;

use ledare_params::{ParamError, Schema, check_quantities};
use ledare_params_cli::{next_flag_value, read_bytes, write_atomic};

struct CliArgs {
    descriptor_sets: Vec<PathBuf>,
    message: String,
    source: String,
    input: PathBuf,
    output: PathBuf,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<CliArgs, ParamError> {
    let mut descriptor_sets = Vec::new();
    let mut message = None;
    let mut source = None;
    let mut positional = Vec::new();
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v)),
            _ => (arg.as_str(), None),
        };
        match flag {
            "--descriptor-set" => {
                descriptor_sets.push(PathBuf::from(next_flag_value(flag, inline, &mut iter)?));
            }
            "--message" => message = Some(next_flag_value(flag, inline, &mut iter)?),
            "--source" => source = Some(next_flag_value(flag, inline, &mut iter)?),
            other if other.starts_with("--") => {
                return Err(ParamError::new(format!("unknown argument {other:?}")));
            }
            _ => positional.push(PathBuf::from(arg)),
        }
    }
    if descriptor_sets.is_empty() {
        return Err(ParamError::new("at least one --descriptor-set is required"));
    }
    let message = message
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ParamError::new("--message is required"))?;
    let source = source
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ParamError::new("--source is required"))?;
    let [input, output]: [PathBuf; 2] = positional.try_into().map_err(|given: Vec<PathBuf>| {
        ParamError::new(format!(
            "expected the input and the output, <in.binpb> <out.binpb>, not {} paths",
            given.len()
        ))
    })?;
    Ok(CliArgs {
        descriptor_sets,
        message,
        source,
        input,
        output,
    })
}

fn run(args: CliArgs) -> Result<(), ParamError> {
    let mut blobs = Vec::with_capacity(args.descriptor_sets.len());
    for path in &args.descriptor_sets {
        blobs.push(read_bytes(path, "descriptor set")?);
    }
    let slices: Vec<&[u8]> = blobs.iter().map(Vec::as_slice).collect();
    let schema = Schema::from_descriptor_sets(&slices)?;
    let bytes = read_bytes(&args.input, "input binpb")?;
    let message = schema.decode_message(&args.message, &bytes)?;
    check_quantities(&schema, &message, &args.source, false)?;
    write_atomic(&args.output, &bytes)
}

fn main() -> ExitCode {
    let result = parse_args(std::env::args().skip(1)).and_then(run);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[path = "check_quantities_tests.rs"]
mod tests;
