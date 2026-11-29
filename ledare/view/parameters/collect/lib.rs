// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Assembles `ledare.view.parameters.ParametersViewData` for one block or
//! variant on one PDK without invoking a Python interpreter or importing any
//! judging library.
//!
//! Reads the target's Bazel-generated binary `CollectManifest`, compiled binary
//! parameter and requirement `.binpb` files (merged and raw input layers),
//! inline BUILD overrides, and protobuf descriptors + `.proto` sources
//! (compiled with `protoc --include_source_info` and `--descriptor_set_in` to
//! harvest field/message docstrings across local and cross-repository imports),
//! then writes deterministic binary `ParametersViewData`.

#![deny(missing_docs)]

pub mod origins;
pub mod schema;
pub mod textproto;
pub mod view;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use collect_manifest_rust_proto::ledare::view::parameters::{CollectManifest, CollectSchema};
use parameters_view_rust_proto::ledare::view::parameters::{
    MessageView, ParametersViewData, RawTextproto,
};

use crate::origins::compute_origins;
use crate::schema::{
    ParsedSchema, SchemaIndex, build_schema_index, parse_schema_spec, schema_groups_compatible,
    select_compatible_schemas,
};
use crate::textproto::format_canonical_txtpb;
use crate::view::build_message_view;

/// CLI usage string for `collect_data`.
pub const USAGE: &str = "\
usage: collect_data --manifest=<manifest.binpb> --out=<data.binpb> \
[--protoc=<protoc>] [--descriptor-set=<set.binpb> ...] \
[--proto-root=<dir> ...] [--proto-file=<file.proto> ...]";

/// Parsed command-line arguments for `collect_data`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    /// Path to the binary `CollectManifest` protobuf.
    pub manifest: PathBuf,
    /// Output path for the binary `ParametersViewData` protobuf.
    pub out: PathBuf,
    /// Optional path to `protoc` for compiling `.proto` source comments.
    pub protoc: Option<PathBuf>,
    /// Optional fallback descriptor sets when `CollectManifest` omits schemas.
    pub descriptor_sets: Vec<PathBuf>,
    /// Optional fallback `-I` proto roots.
    pub proto_roots: Vec<String>,
    /// Optional fallback `.proto` source files.
    pub proto_files: Vec<PathBuf>,
}

/// Parses `collect_data` CLI flags (`--flag=value` and `--flag value`).
pub fn parse_args<I>(args: I) -> Result<Args, String>
where
    I: IntoIterator<Item = String>,
{
    let mut manifest: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut protoc: Option<PathBuf> = None;
    let mut descriptor_sets = Vec::new();
    let mut proto_roots = Vec::new();
    let mut proto_files = Vec::new();

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let (flag, inline_val) = match arg.split_once('=') {
            Some((f, v)) => (f, Some(v.to_owned())),
            None => (arg.as_str(), None),
        };
        let mut take_value = || -> Result<String, String> {
            if let Some(v) = inline_val.clone() {
                Ok(v)
            } else {
                iter.next()
                    .ok_or_else(|| format!("missing value for {flag}"))
            }
        };
        match flag {
            "--manifest" => manifest = Some(PathBuf::from(take_value()?)),
            "--out" => out = Some(PathBuf::from(take_value()?)),
            "--protoc" => protoc = Some(PathBuf::from(take_value()?)),
            "--descriptor-set" => descriptor_sets.push(PathBuf::from(take_value()?)),
            "--proto-root" => proto_roots.push(take_value()?),
            "--proto-file" => proto_files.push(PathBuf::from(take_value()?)),
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    let manifest = manifest.ok_or_else(|| "missing required --manifest".to_owned())?;
    let out = out.ok_or_else(|| "missing required --out".to_owned())?;
    Ok(Args {
        manifest,
        out,
        protoc,
        descriptor_sets,
        proto_roots,
        proto_files,
    })
}

/// Normalized node entry from `CollectManifest`.
#[derive(Clone, Debug)]
pub struct Node {
    /// Repository-qualified canonical Bazel label (unique key in node map).
    pub node_id: String,
    /// Display target label, e.g. `"//blocks/strongarm:strongarm"`.
    pub block: String,
    /// Short target name, e.g. `"strongarm"`.
    pub name: String,
    /// Compiled binary merged parameters `.binpb`.
    pub parameters_binary: PathBuf,
    /// Full proto message name for parameters.
    pub parameters_type: String,
    /// Compiled binary merged requirements `.binpb`, if the block has a spec.
    pub requirements_binary: Option<PathBuf>,
    /// Full proto message name for requirements.
    pub requirements_type: String,
    /// Compiled binary raw `parameters_files` layer `.binpb`.
    pub raw_parameters_binary: Option<PathBuf>,
    /// Original `.txtpb` short path for parameters provenance.
    pub raw_parameters_short: Option<String>,
    /// Explicit dotted parameter paths (used when callers omit inline JSON).
    pub raw_parameter_paths: Vec<String>,
    /// Verbatim JSON-encoded Starlark inline `parameters` dict.
    pub raw_parameters_json: Option<String>,
    /// Compiled binary raw `requirements_files` layer `.binpb`.
    pub raw_requirements_binary: Option<PathBuf>,
    /// Original `.txtpb` short path for requirements provenance.
    pub raw_requirements_short: Option<String>,
    /// Explicit dotted requirement paths.
    pub raw_requirement_paths: Vec<String>,
    /// Verbatim JSON-encoded Starlark inline `requirements` dict.
    pub raw_requirements_json: Option<String>,
    /// Base node key if this target is a `ledare_variant`.
    pub variant_of: Option<String>,
    /// Child block parameter edges (`field_name -> child node_id`), sorted.
    pub children: BTreeMap<String, String>,
}

/// Returns `node.block` unless another node in the manifest shares the same
/// display label from a different repository, in which case non-main-repo
/// targets use their repository-qualified `node.node_id`.
#[must_use]
pub fn display_label<'a>(node: &'a Node, ambiguous_blocks: &HashSet<String>) -> &'a str {
    if ambiguous_blocks.contains(&node.block)
        && node.node_id.strip_prefix("@@") != Some(node.block.as_str())
    {
        &node.node_id
    } else {
        &node.block
    }
}

fn non_empty_path(s: &str) -> Option<PathBuf> {
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

fn non_empty_str(s: &str) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(s.to_owned())
    }
}

fn parse_schema_list(
    schemas: &[CollectSchema],
    fallback: &[ParsedSchema],
) -> Result<Vec<ParsedSchema>, String> {
    if schemas.is_empty() {
        return Ok(fallback.to_vec());
    }
    schemas
        .iter()
        .map(|s| {
            let ds: Vec<PathBuf> = s.descriptor_sets.iter().map(PathBuf::from).collect();
            let pf: Vec<PathBuf> = s.proto_files.iter().map(PathBuf::from).collect();
            parse_schema_spec(&ds, &s.proto_roots, &pf)
        })
        .collect()
}

fn collect_section(
    schema: &Arc<SchemaIndex>,
    nodes: &HashMap<String, Node>,
    root_key: &str,
    pdk: &str,
    is_requirements: bool,
    ambiguous_blocks: &HashSet<String>,
) -> Result<(MessageView, RawTextproto), String> {
    let root = &nodes[root_key];
    let (msg_type, bin_path, section_suffix) = if is_requirements {
        let bin = root
            .requirements_binary
            .as_deref()
            .ok_or_else(|| format!("{}: missing requirements_binary", root.block))?;
        (root.requirements_type.as_str(), bin, "requirements")
    } else {
        (
            root.parameters_type.as_str(),
            root.parameters_binary.as_path(),
            "parameters",
        )
    };

    let bytes = std::fs::read(bin_path).map_err(|e| format!("{}: {e}", bin_path.display()))?;
    let msg = schema.decode_message(msg_type, &bytes)?;

    let base_msg = if let Some(base_key) = &root.variant_of {
        let base_node = nodes
            .get(base_key)
            .ok_or_else(|| format!("base node {base_key:?} missing from CollectManifest"))?;
        let base_bin = if is_requirements {
            base_node.requirements_binary.as_deref()
        } else {
            Some(base_node.parameters_binary.as_path())
        };
        if let Some(path) = base_bin {
            let base_bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            Some(schema.decode_message(msg_type, &base_bytes)?)
        } else {
            None
        }
    } else {
        None
    };

    let origins = compute_origins(
        schema,
        nodes,
        root_key,
        msg_type,
        is_requirements,
        ambiguous_blocks,
    )?;
    let (view, _) = build_message_view(
        schema,
        nodes,
        root_key,
        &msg,
        base_msg.as_ref(),
        &origins,
        is_requirements,
        ambiguous_blocks,
        "",
    )?;
    let proto_file = schema.file_name_for_message(msg_type);
    let raw = RawTextproto {
        title: format!("{}_{pdk}_{section_suffix}.txtpb", root.name),
        subtitle: "canonical merged textproto".to_owned(),
        content: format_canonical_txtpb(schema, &msg, proto_file),
        ..Default::default()
    };
    Ok((view, raw))
}

/// Assembles [`ParametersViewData`] from `manifest` and its schemas.
pub fn build_view_data(
    manifest: &CollectManifest,
    descriptor_sets: &[PathBuf],
    protoc: Option<&Path>,
    proto_roots: &[String],
    proto_files: &[PathBuf],
) -> Result<ParametersViewData, String> {
    let mut nodes: HashMap<String, Node> = HashMap::with_capacity(manifest.nodes.len());
    let mut block_counts: HashMap<String, usize> = HashMap::new();
    for raw in &manifest.nodes {
        let node_id = if raw.id.is_empty() {
            raw.block.clone()
        } else {
            raw.id.clone()
        };
        *block_counts.entry(raw.block.clone()).or_insert(0) += 1;
        let children: BTreeMap<String, String> = raw
            .children
            .iter()
            .map(|c| (c.field.clone(), c.block.clone()))
            .collect();
        nodes.insert(
            node_id.clone(),
            Node {
                node_id,
                block: raw.block.clone(),
                name: raw.name.clone(),
                parameters_binary: PathBuf::from(&raw.parameters_binary),
                parameters_type: raw.parameters_type.clone(),
                requirements_binary: non_empty_path(&raw.requirements_binary),
                requirements_type: raw.requirements_type.clone(),
                raw_parameters_binary: non_empty_path(&raw.raw_parameters_binary),
                raw_parameters_short: non_empty_str(&raw.raw_parameters_short),
                raw_parameter_paths: raw.raw_parameter_paths.clone(),
                raw_parameters_json: non_empty_str(&raw.raw_parameters_json),
                raw_requirements_binary: non_empty_path(&raw.raw_requirements_binary),
                raw_requirements_short: non_empty_str(&raw.raw_requirements_short),
                raw_requirement_paths: raw.raw_requirement_paths.clone(),
                raw_requirements_json: non_empty_str(&raw.raw_requirements_json),
                variant_of: non_empty_str(&raw.variant_of),
                children,
            },
        );
    }

    let ambiguous_blocks: HashSet<String> = block_counts
        .into_iter()
        .filter_map(|(b, count)| (count > 1).then_some(b))
        .collect();

    let root_key = manifest.root.as_str();
    let pdk = manifest.pdk.as_str();
    let root = nodes
        .get(root_key)
        .ok_or_else(|| format!("root node {root_key:?} missing from CollectManifest"))?;

    if root.parameters_type.is_empty() {
        return Err(format!(
            "{}: missing parameters_type in CollectManifest",
            root.block
        ));
    }
    let p_type = root.parameters_type.as_str();
    let r_type = if root.requirements_binary.is_some() {
        if root.requirements_type.is_empty() {
            return Err(format!(
                "{}: missing requirements_type in CollectManifest",
                root.block
            ));
        }
        Some(root.requirements_type.as_str())
    } else {
        None
    };

    let mut cli_fallback = Vec::new();
    if !descriptor_sets.is_empty() || !proto_files.is_empty() {
        cli_fallback.push(parse_schema_spec(
            descriptor_sets,
            proto_roots,
            proto_files,
        )?);
    }

    let p_candidates = parse_schema_list(&manifest.parameter_schemas, &cli_fallback)?;
    let r_candidates = parse_schema_list(&manifest.requirement_schemas, &cli_fallback)?;

    let p_selected = select_compatible_schemas(&p_candidates, None, p_type);
    let (p_schema, r_schema_opt) = if let Some(rt) = r_type {
        let r_selected = select_compatible_schemas(&r_candidates, None, rt);
        if schema_groups_compatible(&p_selected, &r_selected) {
            let mut combined = p_selected;
            combined.extend(r_selected);
            let shared = Arc::new(build_schema_index(&combined, protoc)?);
            (Arc::clone(&shared), Some(shared))
        } else {
            let ps = Arc::new(build_schema_index(&p_selected, protoc)?);
            let rs = Arc::new(build_schema_index(&r_selected, protoc)?);
            (ps, Some(rs))
        }
    } else {
        (Arc::new(build_schema_index(&p_selected, protoc)?), None)
    };

    let mut data = ParametersViewData {
        block: display_label(root, &ambiguous_blocks).to_owned(),
        name: root.name.clone(),
        pdk: pdk.to_owned(),
        ..Default::default()
    };
    if let Some(base_key) = &root.variant_of {
        let base_node = nodes
            .get(base_key)
            .ok_or_else(|| format!("base node {base_key:?} missing from CollectManifest"))?;
        data.variant_of = display_label(base_node, &ambiguous_blocks).to_owned();
        data.variant_of_name = base_node.name.clone();
    }

    let (p_view, p_raw) =
        collect_section(&p_schema, &nodes, root_key, pdk, false, &ambiguous_blocks)?;
    data.parameters = Some(p_view).into();
    data.parameters_raw = Some(p_raw).into();

    if let Some(r_schema) = r_schema_opt.as_ref() {
        let (r_view, r_raw) =
            collect_section(r_schema, &nodes, root_key, pdk, true, &ambiguous_blocks)?;
        data.requirements = Some(r_view).into();
        data.requirements_raw = Some(r_raw).into();
    }

    Ok(data)
}
