// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Per-field provenance tracking across Ledare's variant/file/BUILD/child
//! merge chain.

use std::collections::{HashMap, HashSet};

use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage, ValueRef};
use buffa_descriptor::{DescriptorPool, FieldKind, MessageIndex, SingularKind};
use parameters_view_rust_proto::ledare::view::parameters::OriginKind;

use crate::schema::{FieldRef, MessageSetExtInfo, SchemaIndex, field_display_label};
use crate::view::is_atomic_message;
use crate::{Node, display_label};

/// Computed provenance for one field path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// Merge-layer kind (`ORIGIN_FILE`, `ORIGIN_BUILD`, `ORIGIN_VARIANT_FILE`, ...).
    pub kind: OriginKind,
    /// Short pill label (`"file"`, `"BUILD"`, `"variant"`, child name).
    pub badge: String,
    /// Full location shown inside the inline detail drawer.
    pub location: String,
    /// True when this layer displaced the field via a sibling oneof arm.
    pub cleared: bool,
}

/// Splits dotted field paths while keeping bracketed `[pkg.ext]` names intact.
#[must_use]
pub fn split_field_path(raw_path: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut buf = String::new();
    let mut depth: usize = 0;
    for ch in raw_path.chars() {
        match ch {
            '[' => {
                depth += 1;
                buf.push(ch);
            }
            ']' => {
                depth = depth.saturating_sub(1);
                buf.push(ch);
            }
            '.' if depth == 0 => {
                if !buf.is_empty() {
                    parts.push(std::mem::take(&mut buf));
                }
            }
            _ => buf.push(ch),
        }
    }
    if !buf.is_empty() {
        parts.push(buf);
    }
    parts
}

/// Shortens `blocks/strongarm/parameters/sky130A.txtpb` to
/// `parameters/sky130A.txtpb` when it lives in `block_label`'s package.
#[must_use]
pub fn short_package_path<'a>(short_path: &'a str, block_label: &str) -> &'a str {
    let without_slashes = block_label.strip_prefix("//").unwrap_or(block_label);
    let pkg = without_slashes.split(':').next().unwrap_or("");
    if !pkg.is_empty()
        && let Some(rest) = short_path.strip_prefix(pkg)
        && let Some(stripped) = rest.strip_prefix('/')
    {
        return stripped;
    }
    short_path
}

/// Resolves one field path segment (declared proto field name or `[pkg.ext]`)
/// on message `msg_idx`.
#[must_use]
pub fn lookup_field_or_extension<'a>(
    pool: &'a DescriptorPool,
    msg_idx: MessageIndex,
    seg: &str,
) -> Option<FieldRef<'a>> {
    if let Some(ext_name) = seg.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        let ext = pool.extension_by_name(ext_name)?;
        if ext.extendee() != msg_idx {
            return None;
        }
        return Some(FieldRef::Extension(ext));
    }
    let md = pool.message(msg_idx);
    // `field_by_name` also matches camelCase JSON names; restrict to exact proto field name.
    md.field_by_name(seg)
        .filter(|fd| fd.name() == seg)
        .map(FieldRef::Declared)
}

enum ResolvedField<'a> {
    Pool(FieldRef<'a>),
    MessageSet(&'a MessageSetExtInfo),
}

fn resolve_field<'a>(
    schema: &'a SchemaIndex,
    msg_idx: MessageIndex,
    seg: &str,
) -> Option<ResolvedField<'a>> {
    if let Some(fr) = lookup_field_or_extension(schema.pool(), msg_idx, seg) {
        return Some(ResolvedField::Pool(fr));
    }
    let full_name = schema.pool().message(msg_idx).full_name();
    schema
        .lookup_messageset_extension(full_name, seg)
        .map(ResolvedField::MessageSet)
}

fn message_has_leaf_fields(schema: &SchemaIndex, msg: &DynamicMessage) -> Result<bool, String> {
    let mut found = false;
    let mut sub_msgs = Vec::new();
    msg.for_each_set(&mut |fd, val| {
        if found {
            return;
        }
        match (fd.kind(), val) {
            (FieldKind::Singular(SingularKind::Message(_)), ValueRef::Message(sub)) => {
                sub_msgs.push(sub.to_dynamic());
            }
            _ => {
                found = true;
            }
        }
    });
    if found {
        return Ok(true);
    }
    for sub in &sub_msgs {
        if message_has_leaf_fields(schema, sub)? {
            return Ok(true);
        }
    }
    for (_, sub) in schema.decode_messageset_extensions(msg)? {
        if message_has_leaf_fields(schema, &sub)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn collect_binpb_paths(
    schema: &SchemaIndex,
    msg: &DynamicMessage,
    prefix: &str,
) -> Result<Vec<(String, bool)>, String> {
    let pool = schema.pool();
    let mut paths = Vec::new();
    let mut pending_subs: Vec<(String, MessageIndex, DynamicMessage)> = Vec::new();
    msg.for_each_set(&mut |fd, val| {
        let seg = field_display_label(msg, fd);
        let key = if prefix.is_empty() {
            seg.to_owned()
        } else {
            format!("{prefix}.{seg}")
        };
        if let (FieldKind::Singular(SingularKind::Message(sub_idx)), ValueRef::Message(sub)) =
            (fd.kind(), val)
        {
            pending_subs.push((key, sub_idx, sub.to_dynamic()));
        } else {
            paths.push((key, false));
        }
    });
    for (key, sub_idx, sub_dyn) in pending_subs {
        let presence_only = !message_has_leaf_fields(schema, &sub_dyn)?;
        paths.push((key.clone(), presence_only));
        if !is_atomic_message(pool.message(sub_idx).full_name()) {
            paths.extend(collect_binpb_paths(schema, &sub_dyn, &key)?);
        }
    }
    for (ext, sub_dyn) in schema.decode_messageset_extensions(msg)? {
        let key = if prefix.is_empty() {
            ext.display_key.clone()
        } else {
            format!("{prefix}.{}", ext.display_key)
        };
        let presence_only = !message_has_leaf_fields(schema, &sub_dyn)?;
        paths.push((key.clone(), presence_only));
        if !is_atomic_message(&ext.message_full_name) {
            paths.extend(collect_binpb_paths(schema, &sub_dyn, &key)?);
        }
    }
    Ok(paths)
}

fn dict_has_leaf_fields(
    schema: &SchemaIndex,
    msg_idx: MessageIndex,
    obj: &serde_json::Map<String, serde_json::Value>,
) -> bool {
    for (key, val) in obj {
        let Some(field) = resolve_field(schema, msg_idx, key) else {
            continue;
        };
        match field {
            ResolvedField::Pool(fr) => match fr.descriptor().kind() {
                FieldKind::Singular(SingularKind::Message(sub_idx)) => {
                    if let Some(sub_obj) = val.as_object()
                        && dict_has_leaf_fields(schema, sub_idx, sub_obj)
                    {
                        return true;
                    }
                }
                _ => return true,
            },
            ResolvedField::MessageSet(ext) => {
                if let Some(sub_obj) = val.as_object()
                    && dict_has_leaf_fields(schema, ext.message_idx, sub_obj)
                {
                    return true;
                }
            }
        }
    }
    false
}

/// What an inline dict states of a message, `collect_inline_dict_paths`'.
#[derive(Default)]
struct DictPaths {
    /// The field paths that it states, each with whether it states only a
    /// message's presence.
    stated: Vec<(String, bool)>,
    /// The paths of the lists and maps that it clears, in a variant's
    /// overlay, where they set nothing.
    cleared: Vec<String>,
}

/// The field paths that an inline dict states, each with whether it states
/// only a message's presence, and those that it clears. With `overlay`, the
/// dict is a variant's, which `ledare_values` wrote, over the variant's own
/// file, to an overlay of the fields that they set: a key whose value is an
/// empty list or map clears the file's there and sets nothing, so its field
/// keeps the base's value. Its path is then left out of the first, and given
/// in the second, which the file's layer leaves out too.
fn collect_inline_dict_paths(
    schema: &SchemaIndex,
    msg_idx: MessageIndex,
    raw_json: &str,
    overlay: bool,
) -> Result<DictPaths, String> {
    let decoded: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("parsing inline BUILD JSON: {e}"))?;
    let Some(root_obj) = decoded.as_object() else {
        return Ok(DictPaths::default());
    };
    let mut paths = Vec::new();
    let mut cleared = Vec::new();

    fn walk(
        schema: &SchemaIndex,
        cur_idx: MessageIndex,
        obj: &serde_json::Map<String, serde_json::Value>,
        prefix: &str,
        overlay: bool,
        paths: &mut Vec<(String, bool)>,
        cleared: &mut Vec<String>,
    ) {
        let pool = schema.pool();
        for (key, val) in obj {
            let Some(field) = resolve_field(schema, cur_idx, key) else {
                continue;
            };
            let (seg, sub_msg_idx) = match field {
                ResolvedField::Pool(fr) => (
                    fr.key(),
                    match fr.descriptor().kind() {
                        FieldKind::Singular(SingularKind::Message(sub_idx)) => Some(sub_idx),
                        _ => None,
                    },
                ),
                ResolvedField::MessageSet(ext) => (ext.display_key.as_str(), Some(ext.message_idx)),
            };
            let full = if prefix.is_empty() {
                seg.to_owned()
            } else {
                format!("{prefix}.{seg}")
            };
            if let Some(sub_idx) = sub_msg_idx
                && let Some(sub_obj) = val.as_object()
            {
                let presence_only = !dict_has_leaf_fields(schema, sub_idx, sub_obj);
                paths.push((full.clone(), presence_only));
                if !is_atomic_message(pool.message(sub_idx).full_name()) {
                    walk(schema, sub_idx, sub_obj, &full, overlay, paths, cleared);
                }
            } else if overlay
                && (val.as_array().is_some_and(Vec::is_empty)
                    || val.as_object().is_some_and(serde_json::Map::is_empty))
            {
                // An empty list or map, which an overlay doesn't carry.
                cleared.push(full);
            } else {
                paths.push((full, false));
            }
        }
    }

    walk(
        schema,
        msg_idx,
        root_obj,
        "",
        overlay,
        &mut paths,
        &mut cleared,
    );
    Ok(DictPaths {
        stated: paths,
        cleared,
    })
}

fn record_layer_paths(
    origins: &mut HashMap<String, Origin>,
    present: &mut HashSet<String>,
    schema: &SchemaIndex,
    root_idx: MessageIndex,
    layer_paths: &[(String, bool)],
    origin: &Origin,
) {
    let pool = schema.pool();
    for (raw_path, presence_only) in layer_paths {
        let segs = split_field_path(raw_path);
        let mut cur_idx = Some(root_idx);
        let mut prefix = String::new();
        for (idx, seg) in segs.iter().enumerate() {
            let Some(msg_idx) = cur_idx else {
                break;
            };
            let Some(field) = resolve_field(schema, msg_idx, seg) else {
                break;
            };
            let canonical_seg = match field {
                ResolvedField::Pool(fr) => fr.key(),
                ResolvedField::MessageSet(ext) => ext.display_key.as_str(),
            };
            let key = if prefix.is_empty() {
                canonical_seg.to_owned()
            } else {
                format!("{prefix}.{canonical_seg}")
            };
            let next_sub_idx = match field {
                ResolvedField::Pool(fr) => {
                    let fd = fr.descriptor();
                    if idx == segs.len() - 1 && (!*presence_only || !present.contains(&key)) {
                        origins.insert(key.clone(), origin.clone());
                        present.insert(key.clone());
                        if !fr.is_extension()
                            && let Some(oi) = fd.oneof_index()
                        {
                            let md = pool.message(msg_idx);
                            if let Some(oneof) = md.oneofs().get(oi as usize) {
                                for &sib_idx in oneof.field_indices() {
                                    let Some(sib) = md.fields().get(sib_idx as usize) else {
                                        continue;
                                    };
                                    if sib.name() == fd.name() {
                                        continue;
                                    }
                                    let sib_key = if prefix.is_empty() {
                                        sib.name().to_owned()
                                    } else {
                                        format!("{prefix}.{}", sib.name())
                                    };
                                    let sib_prefix = format!("{sib_key}.");
                                    let displaced: Vec<String> = present
                                        .iter()
                                        .filter(|p| *p == &sib_key || p.starts_with(&sib_prefix))
                                        .cloned()
                                        .collect();
                                    for p in displaced {
                                        present.remove(&p);
                                        origins.insert(
                                            p,
                                            Origin {
                                                kind: origin.kind,
                                                badge: origin.badge.clone(),
                                                location: origin.location.clone(),
                                                cleared: true,
                                            },
                                        );
                                    }
                                }
                            }
                        }
                    }
                    match fd.kind() {
                        FieldKind::Singular(SingularKind::Message(sub_idx)) => Some(sub_idx),
                        _ => None,
                    }
                }
                ResolvedField::MessageSet(ext) => {
                    if idx == segs.len() - 1 && (!*presence_only || !present.contains(&key)) {
                        origins.insert(key.clone(), origin.clone());
                        present.insert(key.clone());
                    }
                    Some(ext.message_idx)
                }
            };
            if let Some(sub_idx) = next_sub_idx
                && !is_atomic_message(pool.message(sub_idx).full_name())
            {
                cur_idx = Some(sub_idx);
                prefix = key;
            } else {
                cur_idx = None;
            }
        }
    }
}

/// Computes per-field-path provenance by replaying the variant/file/BUILD/child
/// layer chain from oldest ancestor to `node_key`.
pub fn compute_origins(
    schema: &SchemaIndex,
    nodes: &HashMap<String, Node>,
    node_key: &str,
    msg_full_name: &str,
    is_requirements: bool,
    ambiguous_blocks: &HashSet<String>,
) -> Result<HashMap<String, Origin>, String> {
    let mut chain: Vec<&Node> = Vec::new();
    let mut seen = HashSet::new();
    let mut cur: Option<&str> = Some(node_key);
    while let Some(key) = cur {
        if !seen.insert(key.to_owned()) {
            break;
        }
        let node = nodes
            .get(key)
            .ok_or_else(|| format!("node {key:?} missing from CollectManifest"))?;
        chain.push(node);
        cur = node.variant_of.as_deref();
    }
    chain.reverse(); // root base block first, target last

    let target_node = nodes
        .get(node_key)
        .ok_or_else(|| format!("node {node_key:?} missing from CollectManifest"))?;
    let is_variant_target = chain.len() > 1;
    let mut origins: HashMap<String, Origin> = HashMap::new();
    let mut present: HashSet<String> = HashSet::new();
    let root_idx = schema.message_index(msg_full_name)?;

    for (idx, layer_node) in chain.iter().enumerate() {
        let is_root_base = idx == 0;
        let is_target_own = layer_node.node_id == target_node.node_id;
        let via_label = display_label(layer_node, ambiguous_blocks);
        let via = if is_target_own {
            String::new()
        } else {
            format!(" (via {via_label})")
        };

        let raw_binary = if is_requirements {
            layer_node.raw_requirements_binary.as_deref()
        } else {
            layer_node.raw_parameters_binary.as_deref()
        };
        let raw_short = if is_requirements {
            layer_node.raw_requirements_short.as_deref()
        } else {
            layer_node.raw_parameters_short.as_deref()
        };
        let explicit_paths = if is_requirements {
            &layer_node.raw_requirement_paths
        } else {
            &layer_node.raw_parameter_paths
        };
        let mut raw_paths: Vec<(String, bool)> =
            explicit_paths.iter().map(|p| (p.clone(), false)).collect();
        let raw_json = if is_requirements {
            layer_node.raw_requirements_json.as_deref()
        } else {
            layer_node.raw_parameters_json.as_deref()
        };
        let mut cleared: Vec<String> = Vec::new();
        if let Some(json_str) = raw_json {
            let dict = collect_inline_dict_paths(schema, root_idx, json_str, !is_root_base)?;
            raw_paths.extend(dict.stated);
            cleared = dict.cleared;
        }

        // 1. Compiled raw `.binpb` file layer
        if let Some(bin_path) = raw_binary {
            let bytes =
                std::fs::read(bin_path).map_err(|e| format!("{}: {e}", bin_path.display()))?;
            let parsed = schema.decode_message(msg_full_name, &bytes)?;
            let bin_str = bin_path.to_string_lossy();
            let short_rel = short_package_path(raw_short.unwrap_or(&bin_str), &layer_node.block);
            let origin = if is_root_base {
                Origin {
                    kind: OriginKind::ORIGIN_FILE,
                    badge: "file".to_owned(),
                    location: format!("{short_rel}{via}"),
                    cleared: false,
                }
            } else if is_target_own && is_variant_target {
                Origin {
                    kind: OriginKind::ORIGIN_VARIANT_FILE,
                    badge: "variant".to_owned(),
                    location: format!("variant {short_rel}"),
                    cleared: false,
                }
            } else {
                Origin {
                    kind: OriginKind::ORIGIN_VARIANT_FILE,
                    badge: "variant".to_owned(),
                    location: format!("{short_rel}{via}"),
                    cleared: false,
                }
            };
            // A list or a map of the file that the dict clears is in no
            // overlay, so the base's stands (`collect_inline_dict_paths`).
            let mut file_paths = collect_binpb_paths(schema, &parsed, "")?;
            file_paths.retain(|(path, _)| !cleared.contains(path));
            record_layer_paths(
                &mut origins,
                &mut present,
                schema,
                root_idx,
                &file_paths,
                &origin,
            );
        }

        // 2. Inline BUILD dict layer
        if !raw_paths.is_empty() {
            let origin = if is_root_base {
                Origin {
                    kind: OriginKind::ORIGIN_BUILD,
                    badge: "BUILD".to_owned(),
                    location: format!("BUILD.bazel{via}"),
                    cleared: false,
                }
            } else if is_target_own && is_variant_target {
                Origin {
                    kind: OriginKind::ORIGIN_VARIANT_BUILD,
                    badge: "variant".to_owned(),
                    location: "variant BUILD.bazel".to_owned(),
                    cleared: false,
                }
            } else {
                Origin {
                    kind: OriginKind::ORIGIN_VARIANT_BUILD,
                    badge: "variant".to_owned(),
                    location: format!("BUILD.bazel{via}"),
                    cleared: false,
                }
            };
            record_layer_paths(
                &mut origins,
                &mut present,
                schema,
                root_idx,
                &raw_paths,
                &origin,
            );
        }

        // 3. Child block fields (parameters only; set on base block and carried
        //    through variants)
        if !is_requirements {
            for (field_name, child_key) in &layer_node.children {
                let child_node = nodes.get(child_key).ok_or_else(|| {
                    format!("child node {child_key:?} missing from CollectManifest")
                })?;
                origins.insert(
                    field_name.clone(),
                    Origin {
                        kind: OriginKind::ORIGIN_CHILD,
                        badge: child_node.name.clone(),
                        location: display_label(child_node, ambiguous_blocks).to_owned(),
                        cleared: false,
                    },
                );
                present.insert(field_name.clone());
            }
        }
    }

    Ok(origins)
}
