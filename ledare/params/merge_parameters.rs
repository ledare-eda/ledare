// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Native CLI for merging and validating compiled binary parameter and
//! requirement protos (`.binpb`), variants, and child block parameters into a
//! deterministic `.binpb` output. A dict of values reaches it as a file, which
//! `write_values` wrote (`ledare_values` in ledare/values.bzl).
//!
//! Usage:
//!
//! ```text
//! merge_parameters --kind=parameters|requirements
//!                  --descriptor-set=<fds.binpb> [--descriptor-set=...]
//!                  --message=<full.proto.Name>
//!                  --source=<display source>
//!                  [--file-binpb=<compiled.binpb>] [--file-path=<short_path>]
//!                  [--base-binpb=<base.binpb> --base-path=<path>
//!                   --variant-of=<block> [--exposed-by=<block>]
//!                   [--clear=<field path>]...]
//!                  [--child=<field>|<target>|<child_message_type>|<child.binpb>]...
//!                  --out-binpb=<out.binpb>
//! ```
//!
//! A variant's parameters' `--clear`, each a path of field names joined by
//! `.`, clears that field of the base before the variant's file merges over
//! it (`ledare_variant`'s `clear`), a singular one too, which a file can't
//! unset.

use std::path::PathBuf;
use std::process::ExitCode;

use buffa_descriptor::reflect::DynamicMessage;
use buffa_descriptor::{FieldKind, SingularKind};
use ledare_params::{
    ChildInput, ParamError, Schema, VariantInput, check_fields, cleared, encode_deterministic,
    exposed_fields, merge_parameters, merge_requirements,
};
use ledare_params_cli::{next_flag_value, read_bytes, write_atomic};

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
    base_binpb: Option<PathBuf>,
    base_path: Option<String>,
    variant_of: Option<String>,
    exposed_by: Option<String>,
    clear: Vec<String>,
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

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<CliArgs, ParamError> {
    let mut kind: Option<Kind> = None;
    let mut descriptor_sets: Vec<PathBuf> = Vec::new();
    let mut message: Option<String> = None;
    let mut source: Option<String> = None;
    let mut file_binpb: Option<PathBuf> = None;
    let mut file_path: Option<String> = None;
    let mut base_binpb: Option<PathBuf> = None;
    let mut base_path: Option<String> = None;
    let mut variant_of: Option<String> = None;
    let mut exposed_by: Option<String> = None;
    let mut clear: Vec<String> = Vec::new();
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
            "--clear" => {
                let val = next_flag_value(flag, inline, &mut iter)?;
                if val.is_empty() || val.split('.').any(str::is_empty) {
                    return Err(ParamError::new(format!(
                        "invalid --clear {val:?}: expected a path of field names joined by '.'"
                    )));
                }
                clear.push(val);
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
    if !clear.is_empty() && variant_of.is_none() {
        return Err(ParamError::new("--clear requires --variant-of"));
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
        if !clear.is_empty() {
            return Err(ParamError::new(
                "--clear is only valid with --kind=parameters",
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
        base_binpb,
        base_path,
        variant_of,
        exposed_by,
        clear,
        children,
        out_binpb,
    })
}

/// The base of a variant's parameters with the fields that it clears
/// (`--clear`) cleared, each a path of `message`'s fields, after checking the
/// base whole, as the merge checks a base, and each path: its first field
/// one that the variant may set, one that its block exposes where `exposed_by`
/// names the block, as a variant in another package sets only those, and none
/// that a child fills in, which the merge fills in again; and its last no
/// required field, which the base would then lack, as the merge checks the
/// base that it is given.
#[allow(clippy::too_many_arguments)]
fn cleared_base(
    schema: &Schema,
    message: &str,
    base: &DynamicMessage,
    base_path: &str,
    paths: &[String],
    source: &str,
    variant_of: &str,
    exposed_by: Option<&str>,
    children: &[RawChildArg],
) -> Result<DynamicMessage, ParamError> {
    check_fields(schema, base, base_path)?;
    let msg_idx = schema.message_index(message)?;
    let exposed = match exposed_by {
        Some(_) => exposed_fields(schema, message)?,
        None => Vec::new(),
    };
    for path in paths {
        let quoted = ledare_literals::quoted(path);
        let names: Vec<&str> = path.split('.').collect();
        let first = names[0];
        if let Some(child) = children.iter().find(|child| child.field == first) {
            return Err(ParamError::new(format!(
                "{source}: clear {quoted}: {first} is {}'s parameters, which the build \
                 fills in from {variant_of}'s children, so a variant can't clear it",
                child.target
            )));
        }
        if let Some(block) = exposed_by
            && !exposed.iter().any(|name| name == first)
        {
            let allowed = if exposed.is_empty() {
                "it has none".to_owned()
            } else {
                exposed.join(", ")
            };
            return Err(ParamError::new(format!(
                "{source}: clear {quoted}: {block} doesn't expose {first} to variants in \
                 other packages, which may set or clear only the fields of {message} with \
                 [(ledare.variant) = true] ({allowed}); a variant in its package may clear any"
            )));
        }

        // The last field's message, through the singular messages that the
        // path names; a path that names no field `cleared` refuses, naming it.
        let pool = schema.pool();
        let mut cur_idx = msg_idx;
        let mut leaf = None;
        for (at, &name) in names.iter().enumerate() {
            let Some(fd) = pool
                .message(cur_idx)
                .field_by_name(name)
                .filter(|fd| fd.name() == name)
            else {
                break;
            };
            if at + 1 == names.len() {
                leaf = Some((cur_idx, fd.number(), fd.name().to_owned()));
                break;
            }
            match fd.kind() {
                FieldKind::Singular(SingularKind::Message(sub_idx)) => cur_idx = sub_idx,
                _ => break,
            }
        }
        if let Some((leaf_idx, number, name)) = leaf
            && schema
                .field_meta(leaf_idx, number)
                .is_some_and(|meta| meta.required)
        {
            return Err(ParamError::new(format!(
                "{source}: clear {quoted}: {name} is a required field of {}, which the base \
                 would then lack: set it in the variant's values instead, as a value that a \
                 variant sets replaces the base's",
                pool.message(leaf_idx).full_name()
            )));
        }
    }
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    cleared(schema, base, &refs, source)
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

            // The base with what the variant clears cleared, which the merge
            // checks as the base, named so.
            let cleared_msg = match (&args.variant_of, &base_msg) {
                (Some(block), Some(msg)) if !args.clear.is_empty() => Some(cleared_base(
                    &schema,
                    &args.message,
                    msg,
                    base_path_str,
                    &args.clear,
                    &args.source,
                    block,
                    args.exposed_by.as_deref(),
                    &args.children,
                )?),
                _ => None,
            };
            let cleared_path = format!(
                "{base_path_str}, cleared of {}",
                args.clear
                    .iter()
                    .map(|path| ledare_literals::quoted(path))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            let variant_input = match (&args.variant_of, cleared_msg.as_ref().or(base_msg.as_ref()))
            {
                (Some(block), Some(msg)) => Some(VariantInput {
                    block,
                    base_path: if cleared_msg.is_some() {
                        &cleared_path
                    } else {
                        base_path_str
                    },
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
                None,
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
                None,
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
