// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Native CLI for merging and validating compiled binary parameter and
//! requirement protos (`.binpb`), inline JSON `--values`, variants, and child
//! block parameters into a deterministic `.binpb` output.
//!
//! Usage:
//!
//! ```text
//! merge_parameters --kind=parameters|requirements
//!                  --descriptor-set=<fds.binpb> [--descriptor-set=...]
//!                  --message=<full.proto.Name>
//!                  --source=<display source>
//!                  [--file-binpb=<compiled.binpb>] [--file-path=<short_path>]
//!                  [--values=<json>]
//!                  [--base-binpb=<base.binpb> --base-path=<path>
//!                   --variant-of=<block> [--exposed-by=<block>]]
//!                  [--child=<field>|<target>|<child_message_type>|<child.binpb>]...
//!                  --out-binpb=<out.binpb>
//! ```

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ledare_params::{
    ChildInput, ParamError, ParamValue, Schema, VariantInput, check_fields, encode_deterministic,
    merge_parameters, merge_requirements,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Parameters,
    Requirements,
}

#[derive(Debug)]
struct RawChildArg {
    field: String,
    target: String,
    message_type: String,
    binpb_path: PathBuf,
}

#[derive(Debug)]
struct CliArgs {
    kind: Kind,
    descriptor_sets: Vec<PathBuf>,
    message: String,
    source: String,
    file_binpb: Option<PathBuf>,
    file_path: Option<String>,
    values: Option<String>,
    base_binpb: Option<PathBuf>,
    base_path: Option<String>,
    variant_of: Option<String>,
    exposed_by: Option<String>,
    children: Vec<RawChildArg>,
    out_binpb: PathBuf,
}

fn parse_child_arg(raw: &str) -> Result<RawChildArg, ParamError> {
    let parts: Vec<&str> = raw.split('|').collect();
    if parts.len() != 4 || parts.iter().any(|p| p.is_empty()) {
        return Err(ParamError::new(format!(
            "invalid --child {raw:?}: expected <field>|<target>|<child_message_type>|<child.binpb>"
        )));
    }
    Ok(RawChildArg {
        field: parts[0].to_owned(),
        target: parts[1].to_owned(),
        message_type: parts[2].to_owned(),
        binpb_path: PathBuf::from(parts[3]),
    })
}

fn next_flag_value<I: Iterator<Item = String>>(
    flag: &str,
    inline: Option<&str>,
    iter: &mut I,
) -> Result<String, ParamError> {
    if let Some(v) = inline {
        return Ok(v.to_owned());
    }
    iter.next()
        .ok_or_else(|| ParamError::new(format!("{flag} requires a value")))
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<CliArgs, ParamError> {
    let mut kind: Option<Kind> = None;
    let mut descriptor_sets: Vec<PathBuf> = Vec::new();
    let mut message: Option<String> = None;
    let mut source: Option<String> = None;
    let mut file_binpb: Option<PathBuf> = None;
    let mut file_path: Option<String> = None;
    let mut values: Option<String> = None;
    let mut base_binpb: Option<PathBuf> = None;
    let mut base_path: Option<String> = None;
    let mut variant_of: Option<String> = None;
    let mut exposed_by: Option<String> = None;
    let mut children: Vec<RawChildArg> = Vec::new();
    let mut out_binpb: Option<PathBuf> = None;

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v)),
            _ => (arg.as_str(), None),
        };
        match flag {
            "--kind" => {
                let val = next_flag_value(flag, inline, &mut iter)?;
                kind = Some(match val.as_str() {
                    "parameters" => Kind::Parameters,
                    "requirements" => Kind::Requirements,
                    other => {
                        return Err(ParamError::new(format!(
                            "unknown --kind {other:?}: expected 'parameters' or 'requirements'"
                        )));
                    }
                });
            }
            "--descriptor-set" => {
                let val = next_flag_value(flag, inline, &mut iter)?;
                descriptor_sets.push(PathBuf::from(val));
            }
            "--message" => {
                message = Some(next_flag_value(flag, inline, &mut iter)?);
            }
            "--source" => {
                source = Some(next_flag_value(flag, inline, &mut iter)?);
            }
            "--file-binpb" => {
                file_binpb = Some(PathBuf::from(next_flag_value(flag, inline, &mut iter)?));
            }
            "--file-path" => {
                file_path = Some(next_flag_value(flag, inline, &mut iter)?);
            }
            "--values" => {
                values = Some(next_flag_value(flag, inline, &mut iter)?);
            }
            "--base-binpb" => {
                base_binpb = Some(PathBuf::from(next_flag_value(flag, inline, &mut iter)?));
            }
            "--base-path" => {
                base_path = Some(next_flag_value(flag, inline, &mut iter)?);
            }
            "--variant-of" => {
                variant_of = Some(next_flag_value(flag, inline, &mut iter)?);
            }
            "--exposed-by" => {
                exposed_by = Some(next_flag_value(flag, inline, &mut iter)?);
            }
            "--child" => {
                let val = next_flag_value(flag, inline, &mut iter)?;
                children.push(parse_child_arg(&val)?);
            }
            "--out-binpb" => {
                out_binpb = Some(PathBuf::from(next_flag_value(flag, inline, &mut iter)?));
            }
            other => {
                return Err(ParamError::new(format!("unknown argument {other:?}")));
            }
        }
    }

    let kind = kind.ok_or_else(|| ParamError::new("--kind is required"))?;
    if descriptor_sets.is_empty() {
        return Err(ParamError::new("at least one --descriptor-set is required"));
    }
    let message = message
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ParamError::new("--message is required"))?;
    let source = source
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ParamError::new("--source is required"))?;
    let out_binpb = out_binpb.ok_or_else(|| ParamError::new("--out-binpb is required"))?;

    if variant_of.is_some() != base_binpb.is_some() {
        return Err(ParamError::new("--variant-of and --base-binpb go together"));
    }
    if base_path.is_some() && base_binpb.is_none() {
        return Err(ParamError::new("--base-path requires --base-binpb"));
    }
    if exposed_by.is_some() && variant_of.is_none() {
        return Err(ParamError::new("--exposed-by requires --variant-of"));
    }
    if file_path.is_some() && file_binpb.is_none() {
        return Err(ParamError::new("--file-path requires --file-binpb"));
    }
    if kind == Kind::Requirements {
        if !children.is_empty() {
            return Err(ParamError::new(
                "--child is only valid with --kind=parameters",
            ));
        }
        if exposed_by.is_some() {
            return Err(ParamError::new(
                "--exposed-by is only valid with --kind=parameters",
            ));
        }
    }

    Ok(CliArgs {
        kind,
        descriptor_sets,
        message,
        source,
        file_binpb,
        file_path,
        values,
        base_binpb,
        base_path,
        variant_of,
        exposed_by,
        children,
        out_binpb,
    })
}

fn read_bytes(path: &Path, label: &str) -> Result<Vec<u8>, ParamError> {
    fs::read(path).map_err(|e| ParamError::new(format!("reading {label} {}: {e}", path.display())))
}

fn write_atomic(out_path: &Path, bytes: &[u8]) -> Result<(), ParamError> {
    let mut partial_os = out_path.as_os_str().to_os_string();
    partial_os.push(format!(".partial.{}", std::process::id()));
    let partial_path = PathBuf::from(partial_os);

    if let Err(err) = fs::write(&partial_path, bytes) {
        let _ = fs::remove_file(&partial_path);
        return Err(ParamError::new(format!(
            "writing {}: {err}",
            out_path.display()
        )));
    }
    if let Err(err) = fs::rename(&partial_path, out_path) {
        let _ = fs::remove_file(&partial_path);
        return Err(ParamError::new(format!(
            "renaming {} to {}: {err}",
            partial_path.display(),
            out_path.display()
        )));
    }
    Ok(())
}

fn run(args: CliArgs) -> Result<(), ParamError> {
    let mut fds_blobs: Vec<Vec<u8>> = Vec::with_capacity(args.descriptor_sets.len());
    for path in &args.descriptor_sets {
        fds_blobs.push(read_bytes(path, "descriptor set")?);
    }
    let fds_slices: Vec<&[u8]> = fds_blobs.iter().map(Vec::as_slice).collect();
    let schema = Schema::from_descriptor_sets(&fds_slices)?;

    let file_msg = match &args.file_binpb {
        Some(path) => {
            let bytes = read_bytes(path, "input binpb")?;
            Some(schema.decode_message(&args.message, &bytes)?)
        }
        None => None,
    };

    let values = match &args.values {
        Some(raw) => Some(ParamValue::from_json_str(raw).map_err(|e| {
            ParamError::new(format!("{}: invalid --values JSON: {e}", args.source))
        })?),
        None => None,
    };

    let base_msg = match &args.base_binpb {
        Some(path) => {
            let bytes = read_bytes(path, "base binpb")?;
            Some(schema.decode_message(&args.message, &bytes)?)
        }
        None => None,
    };

    let result = match args.kind {
        Kind::Parameters => {
            let mut decoded_children = Vec::with_capacity(args.children.len());
            for raw in &args.children {
                let bytes = read_bytes(&raw.binpb_path, "child binpb")?;
                let msg = schema.decode_message(&raw.message_type, &bytes)?;
                let child_src = raw.binpb_path.to_string_lossy();
                check_fields(&schema, &msg, &child_src)?;
                decoded_children.push((raw, msg));
            }
            let child_inputs: Vec<ChildInput<'_>> = decoded_children
                .iter()
                .map(|(raw, msg)| ChildInput {
                    field: &raw.field,
                    target: &raw.target,
                    reference: None,
                    message_type: &raw.message_type,
                    message: msg,
                })
                .collect();

            let base_path_fallback = args
                .base_binpb
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned());
            let base_path_str = args
                .base_path
                .as_deref()
                .or(base_path_fallback.as_deref())
                .unwrap_or("");

            let variant_input = match (&args.variant_of, &base_msg) {
                (Some(block), Some(msg)) => Some(VariantInput {
                    block,
                    base_path: base_path_str,
                    base_msg: msg,
                    exposed_by: args.exposed_by.as_deref(),
                }),
                _ => None,
            };

            let file_path_fallback = args
                .file_binpb
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned());
            let effective_file_path = args.file_path.as_deref().or(file_path_fallback.as_deref());

            merge_parameters(
                &schema,
                &args.message,
                file_msg.as_ref(),
                effective_file_path,
                values.as_ref(),
                &args.source,
                &child_inputs,
                variant_input.as_ref(),
            )?
        }
        Kind::Requirements => {
            let req_source = match &args.file_binpb {
                Some(path) => {
                    let display = args
                        .file_path
                        .as_deref()
                        .map_or_else(|| path.to_string_lossy().into_owned(), str::to_owned);
                    format!("{} ({display})", args.source)
                }
                None => format!("{}, which has no requirement file", args.source),
            };
            let values_source = format!("{}, requirements", args.source);

            let base_path_fallback = args
                .base_binpb
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned());
            let base_path_str = args.base_path.as_deref().or(base_path_fallback.as_deref());

            let base_pair = base_msg.as_ref().map(|m| (m, base_path_str));

            merge_requirements(
                &schema,
                &args.message,
                file_msg.as_ref(),
                &req_source,
                values.as_ref(),
                &values_source,
                base_pair,
            )?
        }
    };

    let bytes = encode_deterministic(&schema, &result)?;
    write_atomic(&args.out_binpb, &bytes)
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(err) = run(args) {
        eprintln!("{err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
#[path = "merge_parameters_tests.rs"]
mod tests;
