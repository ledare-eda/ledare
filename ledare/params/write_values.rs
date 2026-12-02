// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Native CLI that writes a block's or a variant's values on one process,
//! as `ledare_values` states them (ledare/values.bzl): a dict, JSON as
//! `json.encode` gives it, merged over an optional file by the message's
//! descriptor (`with_values`), into a deterministic `.binpb`.
//!
//! For a block it writes the block's whole file, which the block's own merge
//! (`merge_parameters`) then reads as its file, filling in its children and
//! checking its required fields. For a variant (`--variant-of`) it writes an
//! overlay, the fields that the dict and the file set, which the variant's
//! merge applies over its block's as it applies a variant's file. It checks
//! what a variant states of its parameters, each field that the file sets
//! and each key of the dict, before it joins them (`check_variant_sets`), as
//! the merge checks a variant's file.
//!
//! Usage:
//!
//! ```text
//! write_values --descriptor-set=<fds.binpb> [--descriptor-set=...]
//!              --message=<full.proto.Name>
//!              --source=<display source>
//!              [--kind=parameters|requirements]
//!              [--file-binpb=<compiled.binpb>] [--file-path=<short_path>]
//!              [--values=<json>]
//!              [--variant-of=<block> [--exposed-by=<block>]
//!               [--child=<field>|<target>]...]
//!              --out-binpb=<out.binpb>
//! ```

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use buffa::editions::FieldPresence;
use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage as _, ValueRef};
use buffa_descriptor::{FieldKind, MessageIndex, SingularKind};
use ledare_params::{
    ParamError, ParamKey, ParamValue, Schema, check_quantities, encode_deterministic,
    exposed_fields, with_values,
};
use ledare_params_cli::{next_flag_value, read_bytes, write_atomic};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Parameters,
    Requirements,
}

#[derive(Debug)]
struct CliArgs {
    kind: Option<Kind>,
    descriptor_sets: Vec<PathBuf>,
    message: String,
    source: String,
    file_binpb: Option<PathBuf>,
    file_path: Option<String>,
    values: Option<String>,
    variant_of: Option<String>,
    exposed_by: Option<String>,
    children: Vec<(String, String)>,
    out_binpb: PathBuf,
}

fn parse_child_arg(raw: &str) -> Result<(String, String), ParamError> {
    match raw.split_once('|') {
        Some((field, target))
            if !field.is_empty() && !target.is_empty() && !target.contains('|') =>
        {
            Ok((field.to_owned(), target.to_owned()))
        }
        _ => Err(ParamError::new(format!(
            "invalid --child {raw:?}: expected <field>|<target>"
        ))),
    }
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<CliArgs, ParamError> {
    let mut kind: Option<Kind> = None;
    let mut descriptor_sets: Vec<PathBuf> = Vec::new();
    let mut message: Option<String> = None;
    let mut source: Option<String> = None;
    let mut file_binpb: Option<PathBuf> = None;
    let mut file_path: Option<String> = None;
    let mut values: Option<String> = None;
    let mut variant_of: Option<String> = None;
    let mut exposed_by: Option<String> = None;
    let mut children: Vec<(String, String)> = Vec::new();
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
            "--message" => message = Some(next_flag_value(flag, inline, &mut iter)?),
            "--source" => source = Some(next_flag_value(flag, inline, &mut iter)?),
            "--file-binpb" => {
                file_binpb = Some(PathBuf::from(next_flag_value(flag, inline, &mut iter)?));
            }
            "--file-path" => file_path = Some(next_flag_value(flag, inline, &mut iter)?),
            "--values" => values = Some(next_flag_value(flag, inline, &mut iter)?),
            "--variant-of" => variant_of = Some(next_flag_value(flag, inline, &mut iter)?),
            "--exposed-by" => exposed_by = Some(next_flag_value(flag, inline, &mut iter)?),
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
    if file_path.is_some() && file_binpb.is_none() {
        return Err(ParamError::new("--file-path requires --file-binpb"));
    }
    if variant_of.is_some() && kind.is_none() {
        return Err(ParamError::new("--variant-of requires --kind"));
    }
    if (exposed_by.is_some() || !children.is_empty()) && variant_of.is_none() {
        return Err(ParamError::new(
            "--exposed-by and --child require --variant-of",
        ));
    }
    if kind == Some(Kind::Requirements) && (exposed_by.is_some() || !children.is_empty()) {
        return Err(ParamError::new(
            "--exposed-by and --child are only valid with --kind=parameters",
        ));
    }

    Ok(CliArgs {
        kind,
        descriptor_sets,
        message,
        source,
        file_binpb,
        file_path,
        values,
        variant_of,
        exposed_by,
        children,
        out_binpb,
    })
}

/// What a variant states of its block's parameters: its file, the fields and
/// extensions that it sets, and its dict, its keys, each with what its errors
/// name.
struct VariantSets<'a> {
    file: &'a DynamicMessage,
    origin: &'a str,
    values: Option<&'a ParamValue>,
    values_source: &'a str,
}

/// Whose rules a variant's field is checked by: its block, the block that
/// exposes fields to it where it is in another package, and the block's
/// children, each a field and the child's target.
struct Settable<'a> {
    block: &'a str,
    exposed_by: Option<&'a str>,
    children: &'a [(&'a str, &'a str)],
}

/// Checks what a variant states of its block's parameters, each field and
/// extension that its file sets and each key of its dict, before they are
/// joined: outside the package of the block whose parameters message it is
/// (`exposed_by`, that block's label), only the fields that the block
/// exposes, `[(ledare.variant) = true]`, may be set; and no field that one
/// of the block's children fills in, anywhere. A key can leave nothing
/// behind, as an empty list does, so the check is of what is stated, not of
/// what a merge keeps.
///
/// It is the check that `merge_parameters` makes of a variant's file and
/// dict (`check_settable` in merge.rs), with its errors, on the params
/// crate's public API, so that the crate, which the sign-off planners and
/// the Python extension link, stays as it is; `tests::agrees_with_merge`
/// holds the two equal.
fn check_variant_sets(
    schema: &Schema,
    msg_full_name: &str,
    sets: &VariantSets<'_>,
    settable: &Settable<'_>,
) -> Result<(), ParamError> {
    let msg_idx = schema.message_index(msg_full_name)?;
    let md = schema.pool().message(msg_idx);
    let mut file_fields: Vec<(u32, bool)> = Vec::new();
    sets.file.for_each_set(&mut |fd, _| {
        let is_declared = md
            .field(fd.number())
            .is_some_and(|declared| std::ptr::eq(declared, fd));
        file_fields.push((fd.number(), !is_declared));
    });
    for (number, is_ext) in file_fields {
        check_settable(schema, msg_idx, number, is_ext, sets.origin, settable)?;
    }
    for (ext, _) in schema.decode_messageset_extensions(sets.file)? {
        if let Some(exposed_by) = settable.exposed_by
            && !ext.meta.variant_api
        {
            return Err(unexposed(sets.origin, &ext.bracketed_name, exposed_by));
        }
    }
    if let Some(ParamValue::Map(entries)) = sets.values {
        for (key, _) in entries {
            if let ParamKey::Str(name) = key
                && let Some(fd) = md.field_by_name(name).filter(|f| f.name() == name)
            {
                check_settable(
                    schema,
                    msg_idx,
                    fd.number(),
                    false,
                    sets.values_source,
                    settable,
                )?;
            }
        }
    }
    Ok(())
}

fn unexposed(where_str: &str, name: &str, exposed_by: &str) -> ParamError {
    ParamError::new(format!(
        "{where_str}: {name}: {exposed_by} doesn't expose it to variants in other \
         packages, which may set only the fields and extensions with \
         [(ledare.variant) = true]; a variant in its package may set any"
    ))
}

fn check_settable(
    schema: &Schema,
    msg_idx: MessageIndex,
    number: u32,
    is_extension: bool,
    where_str: &str,
    settable: &Settable<'_>,
) -> Result<(), ParamError> {
    let pool = schema.pool();
    let md = pool.message(msg_idx);

    if is_extension {
        let ext = pool.extension_for(msg_idx, number).ok_or_else(|| {
            ParamError::new(format!(
                "{where_str}: unknown extension #{number} on {}",
                md.full_name()
            ))
        })?;
        let exposed_itself = schema
            .field_meta(msg_idx, number)
            .is_some_and(|m| m.variant_api);
        if let Some(exposed_by) = settable.exposed_by
            && !exposed_itself
        {
            return Err(unexposed(
                where_str,
                &format!("[{}]", ext.full_name()),
                exposed_by,
            ));
        }
        return Ok(());
    }

    let fd = md.field(number).ok_or_else(|| {
        ParamError::new(format!(
            "{where_str}: unknown field #{number} on {}",
            md.full_name()
        ))
    })?;
    let name = fd.name();
    for (field, target) in settable.children {
        if *field == name {
            return Err(ParamError::new(format!(
                "{where_str}: {name}: the field is {target}'s parameters, which the build \
                 fills in from {}'s children, so a variant can't set it",
                settable.block
            )));
        }
    }

    // As the merge's: the exposed fields are read, and a oneof exposed
    // unalike refused, also where nothing is exposed to the variant alone.
    let allowed = exposed_fields(schema, md.full_name())
        .map_err(|e| ParamError::new(format!("{where_str}: {e}")))?;
    if let Some(exposed_by) = settable.exposed_by
        && !allowed.iter().any(|a| a == name)
    {
        let allowed_list = if allowed.is_empty() {
            "it has none".to_owned()
        } else {
            allowed.join(", ")
        };
        return Err(ParamError::new(format!(
            "{where_str}: {name}: {exposed_by} doesn't expose it to variants in other \
             packages, which may set only the fields of {} with [(ledare.variant) = true] \
             ({allowed_list}); a variant in its package may set any",
            md.full_name()
        )));
    }
    Ok(())
}

/// Refuses what a variant's dict states that its overlay can't carry: a
/// field of implicit presence set to its default, which no file, written or
/// a variant's own, holds, as its default isn't written. The variant's merge
/// visits only the fields that the overlay sets, so its block's value would
/// stay where the dict replaced it, silently, as `merge_parameters` applied
/// the dict itself before step 2 of proposals/done/symbolic_block_macros.md.
/// `overlay` is what `with_values` made of the file and the dict; a key is
/// refused where its field holds no value there.
fn check_carried(
    schema: &Schema,
    overlay: &DynamicMessage,
    values: &ParamValue,
    path: &str,
    values_source: &str,
) -> Result<(), ParamError> {
    let ParamValue::Map(entries) = values else {
        return Ok(());
    };
    let md = schema.pool().message(overlay.message_index());
    for (key, value) in entries {
        let ParamKey::Str(name) = key else {
            continue;
        };
        let Some(fd) = md.field_by_name(name).filter(|f| f.name() == name) else {
            continue;
        };
        let at = if path.is_empty() {
            name.clone()
        } else {
            format!("{path}.{name}")
        };
        match fd.kind() {
            FieldKind::Singular(SingularKind::Message(_)) => {
                if let ValueRef::Message(sub) = overlay.get(fd) {
                    check_carried(schema, &sub.to_dynamic(), value, &at, values_source)?;
                }
            }
            FieldKind::Singular(_) => {
                if fd.presence() == FieldPresence::Implicit && !overlay.has(fd) {
                    return Err(ParamError::new(format!(
                        "{values_source}: {at}: {} is the field's default, which a variant \
                         can't state: the field has implicit presence, so its default isn't \
                         written, and the variant's overlay, as its file, would leave its \
                         block's value; give the field explicit presence",
                        value.python_repr()
                    )));
                }
            }
            FieldKind::List(_) | FieldKind::Map { .. } => {}
        }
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
    let msg_idx = schema.message_index(&args.message)?;

    let file = match &args.file_binpb {
        Some(path) => {
            let bytes = read_bytes(path, "input binpb")?;
            schema.decode_message(&args.message, &bytes)?
        }
        None => DynamicMessage::new(Arc::clone(schema.pool()), msg_idx),
    };
    let origin = match (&args.file_path, &args.file_binpb) {
        (Some(path), _) => format!("{} ({path})", args.source),
        (None, Some(path)) => format!("{} ({})", args.source, path.display()),
        (None, None) => args.source.clone(),
    };
    let values_source = match args.kind {
        Some(Kind::Parameters) => format!("{}, parameters", args.source),
        Some(Kind::Requirements) => format!("{}, requirements", args.source),
        None => args.source.clone(),
    };
    let values = match &args.values {
        Some(raw) => Some(ParamValue::from_json_str(raw).map_err(|e| {
            ParamError::new(format!("{}: invalid --values JSON: {e}", args.source))
        })?),
        None => None,
    };

    // A variant's file merges over its block's built file as a set of
    // changes, each quantity whole; a block's is its parameters.
    check_quantities(&schema, &file, &origin, args.variant_of.is_some())?;
    if let (Some(block), Some(Kind::Parameters)) = (&args.variant_of, args.kind) {
        let children: Vec<(&str, &str)> = args
            .children
            .iter()
            .map(|(field, target)| (field.as_str(), target.as_str()))
            .collect();
        check_variant_sets(
            &schema,
            &args.message,
            &VariantSets {
                file: &file,
                origin: &origin,
                values: values.as_ref(),
                values_source: &values_source,
            },
            &Settable {
                block,
                exposed_by: args.exposed_by.as_deref(),
                children: &children,
            },
        )?;
    }
    let result = match &values {
        Some(vals) => with_values(&schema, &file, vals, &values_source)?,
        None => file,
    };

    // A block's file is its whole message, whose unwritten default is the
    // field's value; a variant's overlay merges by the fields that it sets.
    if args.variant_of.is_some()
        && let Some(vals) = &values
    {
        check_carried(&schema, &result, vals, "", &values_source)?;
    }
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
#[path = "write_values_tests.rs"]
mod tests;
