// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Overlay merging (`replaced`), dot-path field clearing (`cleared`),
//! variant field exposure (`exposed_fields`), and full parameter/requirement
//! merging with variants and child blocks (`merge_parameters`,
//! `merge_requirements`).

use std::collections::BTreeMap;
use std::sync::Arc;

use buffa_descriptor::reflect::{
    DynamicMessage, ReflectMessage as _, ReflectMessageMut as _, Value, ValueRef,
};
use buffa_descriptor::{FieldKind, MessageIndex, SingularKind};

use crate::ParamError;
use crate::encode::encode_deterministic;
use crate::schema::Schema;
use crate::validate::{check_fields, check_quantities, is_quantity_message};
use crate::values::{ParamKey, ParamValue, with_values};

/// One child block's parameters to fill into a parent's parameters message.
#[derive(Clone, Debug)]
pub struct ChildInput<'a> {
    /// Field name on the parent's parameters message.
    pub field: &'a str,
    /// Child block target label (e.g. `//c:input`).
    pub target: &'a str,
    /// Optional Python generator reference (e.g. `mod:_PIN`) for diagnostics.
    pub reference: Option<&'a str>,
    /// Fully-qualified proto message name of the child's parameters.
    pub message_type: &'a str,
    /// Decoded child parameters message.
    pub message: &'a DynamicMessage,
}

/// Variant merge context: base block target, base parameters message, and
/// optional owning block label when outside the owning block's package.
#[derive(Clone, Debug)]
pub struct VariantInput<'a> {
    /// Target label of the block this variant is a variant of.
    pub block: &'a str,
    /// Display path/source for the base message (used when checking `base_msg`).
    pub base_path: &'a str,
    /// Decoded base block parameters message.
    pub base_msg: &'a DynamicMessage,
    /// Target label of the block whose parameters message defines
    /// `[(ledare.variant) = true]`, when this variant lives in another package.
    pub exposed_by: Option<&'a str>,
}

/// Returns `base` with all fields set in `changes` replaced field-by-field
/// (including extensions and MessageSet extensions), after verifying every
/// `ledare.Quantity` in `changes` is set whole and of its field's dimension.
///
/// Does not run `check_fields` on the merged result.
pub fn replaced(
    schema: &Schema,
    base: &DynamicMessage,
    changes: &DynamicMessage,
    source: &str,
) -> Result<DynamicMessage, ParamError> {
    check_quantities(schema, changes, source, true)?;
    let mut merged = base.clone();
    replace_into(schema, &mut merged, changes)?;
    Ok(merged)
}

fn replace_into(
    schema: &Schema,
    target: &mut DynamicMessage,
    changes: &DynamicMessage,
) -> Result<(), ParamError> {
    let pool = Arc::clone(schema.pool());

    let mut ops: Vec<(u32, Value)> = Vec::new();
    changes.for_each_set(&mut |fd, val| {
        ops.push((fd.number(), val.to_owned()));
    });

    for (number, val) in ops {
        let md = pool.message(target.message_index());
        let fd = md
            .field(number)
            .or_else(|| {
                pool.extension_for(target.message_index(), number)
                    .map(|ext| ext.field())
            })
            .ok_or_else(|| {
                ParamError::new(format!("field #{number} not found on {}", md.full_name()))
            })?;

        match (fd.kind(), val) {
            (FieldKind::List(_) | FieldKind::Map { .. }, owned) => {
                target
                    .try_set(fd, owned)
                    .map_err(|e| ParamError::new(e.to_string()))?;
            }
            (FieldKind::Singular(SingularKind::Message(sub_idx)), Value::Message(sub_changes)) => {
                if is_quantity_message(schema, sub_idx) {
                    target
                        .try_set(fd, Value::Message(sub_changes))
                        .map_err(|e| ParamError::new(e.to_string()))?;
                } else {
                    let mut sub_target = if target.has(fd) {
                        match target.get(fd) {
                            ValueRef::Message(existing) => existing.to_dynamic(),
                            _ => DynamicMessage::new(Arc::clone(&pool), sub_idx),
                        }
                    } else {
                        DynamicMessage::new(Arc::clone(&pool), sub_idx)
                    };
                    replace_into(schema, &mut sub_target, &sub_changes)?;
                    target
                        .try_set(fd, Value::Message(sub_target))
                        .map_err(|e| ParamError::new(e.to_string()))?;
                }
            }
            (FieldKind::Singular(_), owned) => {
                target
                    .try_set(fd, owned)
                    .map_err(|e| ParamError::new(e.to_string()))?;
            }
        }
    }

    // Merge MessageSet extensions if this message uses MessageSet wire format.
    if schema.is_message_set(target.message_index()) {
        let change_ms = schema.decode_messageset_extensions(changes)?;
        let change_unknowns = schema.preserved_messageset_unknowns(changes);
        if !change_ms.is_empty() || !change_unknowns.is_empty() {
            let mut merged_ms: BTreeMap<u32, DynamicMessage> = schema
                .decode_messageset_extensions(target)?
                .into_iter()
                .map(|(ext, sub)| (ext.number, sub))
                .collect();
            for (ext, sub_changes) in change_ms {
                if is_quantity_message(schema, ext.message_idx) {
                    merged_ms.insert(ext.number, sub_changes);
                } else {
                    let entry = merged_ms
                        .entry(ext.number)
                        .or_insert_with(|| DynamicMessage::new(Arc::clone(&pool), ext.message_idx));
                    replace_into(schema, entry, &sub_changes)?;
                }
            }
            let mut known_items: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
            for (type_id, sub) in &merged_ms {
                known_items.insert(*type_id, encode_deterministic(schema, sub)?);
            }
            let mut preserved_unknowns = schema.preserved_messageset_unknowns(target);
            preserved_unknowns.extend(change_unknowns);
            let rebuilt_bytes = crate::encode::encode_with_messageset_items(
                schema,
                target,
                &known_items,
                &preserved_unknowns,
            )?;
            *target = DynamicMessage::decode_with_options(
                pool,
                target.message_index(),
                &rebuilt_bytes,
                &crate::schema::decode_options(),
            )
            .map_err(|e| ParamError::new(format!("re-decoding MessageSet: {e}")))?;
        }
    }

    Ok(())
}

/// Returns `base` with every dot-separated field path in `paths` cleared.
///
/// Rejects unknown fields, non-singular-message intermediates, and any path
/// descending into a `ledare.Quantity` (which must be cleared whole). No-op
/// when an intermediate submessage is unset.
pub fn cleared(
    schema: &Schema,
    base: &DynamicMessage,
    paths: &[&str],
    source: &str,
) -> Result<DynamicMessage, ParamError> {
    let pool = schema.pool();
    let mut result = base.clone();

    for &path in paths {
        let names: Vec<&str> = path.split('.').collect();
        let mut cur_idx = result.message_index();

        for &name in &names[..names.len() - 1] {
            let md = pool.message(cur_idx);
            let field = md.field_by_name(name).filter(|f| f.name() == name);
            let nested_idx = match field.map(|f| f.kind()) {
                Some(FieldKind::Singular(SingularKind::Message(sub_idx))) => Some(sub_idx),
                _ => None,
            };
            let Some(sub_idx) = nested_idx else {
                return Err(ParamError::new(format!(
                    "{source}: clear {}: {name} is no field of {} that holds one message",
                    ledare_literals::quoted(path),
                    md.full_name()
                )));
            };
            if is_quantity_message(schema, sub_idx) {
                return Err(ParamError::new(format!(
                    "{source}: clear {}: {name} is a quantity, which is cleared whole, \
                     its value with its unit",
                    ledare_literals::quoted(path)
                )));
            }
            cur_idx = sub_idx;
        }

        let last_name = names[names.len() - 1];
        let leaf_md = pool.message(cur_idx);
        let Some(last_fd) = leaf_md
            .field_by_name(last_name)
            .filter(|f| f.name() == last_name)
        else {
            return Err(ParamError::new(format!(
                "{source}: clear {}: {} has no field {last_name}",
                ledare_literals::quoted(path),
                leaf_md.full_name()
            )));
        };

        // Walk mutably through set intermediates and clear the leaf if reached.
        clear_path_mut(pool, &mut result, &names[..names.len() - 1], last_fd);
    }

    Ok(result)
}

fn clear_path_mut(
    pool: &buffa_descriptor::DescriptorPool,
    msg: &mut DynamicMessage,
    intermediates: &[&str],
    last_fd: &buffa_descriptor::FieldDescriptor,
) {
    let mut current = msg;
    for &name in intermediates {
        let md = pool.message(current.message_index());
        let Some(fd) = md.field_by_name(name).filter(|f| f.name() == name) else {
            return;
        };
        if !current.has(fd) {
            return;
        }
        match current.field_mut(fd) {
            Some(Value::Message(sub)) => current = sub,
            _ => return,
        }
    }
    current.clear(last_fd);
}

/// Returns the top-level declared field names of `msg_full_name` marked
/// `[(ledare.variant) = true]`, in declaration order.
///
/// Rejects any oneof whose members are exposed unequally.
pub fn exposed_fields(schema: &Schema, msg_full_name: &str) -> Result<Vec<String>, ParamError> {
    let msg_idx = schema.message_index(msg_full_name)?;
    exposed_fields_by_index(schema, msg_idx)
}

fn exposed_fields_by_index(
    schema: &Schema,
    msg_idx: MessageIndex,
) -> Result<Vec<String>, ParamError> {
    let md = schema.pool().message(msg_idx);
    let names: Vec<String> = md
        .fields()
        .iter()
        .filter(|fd| {
            schema
                .field_meta(msg_idx, fd.number())
                .is_some_and(|m| m.variant_api)
        })
        .map(|fd| fd.name().to_owned())
        .collect();

    for oneof in md.oneofs() {
        let members: Vec<&str> = oneof
            .field_indices()
            .iter()
            .filter_map(|&idx| md.fields().get(idx as usize))
            .map(|fd| fd.name())
            .collect();
        let some: Vec<&str> = members
            .iter()
            .copied()
            .filter(|name| names.iter().any(|n| n == name))
            .collect();
        if !some.is_empty() && some.len() != members.len() {
            let not_exposed: Vec<&str> = members
                .iter()
                .copied()
                .filter(|name| !names.iter().any(|n| n == name))
                .collect();
            return Err(ParamError::new(format!(
                "{}: the members of its oneof {} are exposed unalike ({}, not {}): \
                 a variant that set one would clear the other, so all or none has \
                 [(ledare.variant) = true]",
                md.full_name(),
                oneof.name(),
                some.join(", "),
                not_exposed.join(", ")
            )));
        }
    }

    Ok(names)
}

/// Merges a block's or variant's parameters from its optional file message,
/// optional inline values dict, optional base variant, and child block
/// parameters, running `check_fields` on the final merged result.
#[allow(clippy::too_many_arguments)]
pub fn merge_parameters(
    schema: &Schema,
    msg_full_name: &str,
    file_msg: Option<&DynamicMessage>,
    file_path: Option<&str>,
    values: Option<&ParamValue>,
    source: &str,
    children: &[ChildInput<'_>],
    variant: Option<&VariantInput<'_>>,
) -> Result<DynamicMessage, ParamError> {
    let msg_idx = schema.message_index(msg_full_name)?;
    let empty = DynamicMessage::new(Arc::clone(schema.pool()), msg_idx);
    let own_file = file_msg.unwrap_or(&empty);
    let origin = match file_path {
        Some(path) => format!("{source} ({path})"),
        None => source.to_owned(),
    };
    let values_source = format!("{source}, parameters");

    let mut result = match variant {
        None => {
            check_quantities(schema, own_file, &origin, false)?;
            match values {
                Some(vals) => with_values(schema, own_file, vals, &values_source)?,
                None => own_file.clone(),
            }
        }
        Some(v) => {
            check_fields(schema, v.base_msg, v.base_path)?;
            let after_file = replaced(schema, v.base_msg, own_file, &origin)?;
            let mut merged = match values {
                Some(vals) => with_values(schema, &after_file, vals, &values_source)?,
                None => after_file,
            };

            // Verify every field/extension set in the variant's file is allowed.
            let pool = schema.pool();
            let md = pool.message(msg_idx);
            let mut file_fields: Vec<(u32, bool)> = Vec::new();
            own_file.for_each_set(&mut |fd, _| {
                let is_declared = md
                    .field(fd.number())
                    .is_some_and(|declared| std::ptr::eq(declared, fd));
                file_fields.push((fd.number(), !is_declared));
            });
            for (number, is_ext) in file_fields {
                check_settable(schema, msg_idx, number, is_ext, &origin, v, children)?;
            }
            for (ext, _) in schema.decode_messageset_extensions(own_file)? {
                check_messageset_settable(&ext.bracketed_name, ext.meta.variant_api, &origin, v)?;
            }

            // Verify every field set in the variant's inline values is allowed.
            if let Some(ParamValue::Map(entries)) = values {
                for (key, _) in entries {
                    if let ParamKey::Str(name) = key
                        && let Some(fd) = md.field_by_name(name).filter(|f| f.name() == name)
                    {
                        check_settable(
                            schema,
                            msg_idx,
                            fd.number(),
                            false,
                            &values_source,
                            v,
                            children,
                        )?;
                    }
                }
            }

            // Clear child fields inherited from the base block so they are
            // filled anew from the children.
            for child in children {
                if let Some(fd) = md
                    .field_by_name(child.field)
                    .filter(|f| f.name() == child.field)
                {
                    merged.clear(fd);
                }
            }
            merged
        }
    };

    for child in children {
        fill_child(schema, &mut result, child, source)?;
    }

    check_fields(schema, &result, &origin)?;
    Ok(result)
}

fn check_messageset_settable(
    bracketed_name: &str,
    exposed_itself: bool,
    where_str: &str,
    variant: &VariantInput<'_>,
) -> Result<(), ParamError> {
    if let Some(exposed_by) = variant.exposed_by
        && !exposed_itself
    {
        return Err(ParamError::new(format!(
            "{where_str}: {bracketed_name}: {exposed_by} doesn't expose it to variants \
             in other packages, which may set only the fields and extensions with \
             [(ledare.variant) = true]; a variant in its package may set any"
        )));
    }
    Ok(())
}

fn check_settable(
    schema: &Schema,
    msg_idx: MessageIndex,
    number: u32,
    is_extension: bool,
    where_str: &str,
    variant: &VariantInput<'_>,
    children: &[ChildInput<'_>],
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
        let name = format!("[{}]", ext.full_name());
        let exposed_itself = schema
            .field_meta(msg_idx, number)
            .is_some_and(|m| m.variant_api);
        if let Some(exposed_by) = variant.exposed_by
            && !exposed_itself
        {
            return Err(ParamError::new(format!(
                "{where_str}: {name}: {exposed_by} doesn't expose it to variants in \
                 other packages, which may set only the fields and extensions with \
                 [(ledare.variant) = true]; a variant in its package may set any"
            )));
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
    for child in children {
        if child.field == name {
            return Err(ParamError::new(format!(
                "{where_str}: {name}: the field is {}'s parameters, which the build fills \
                 in from {}'s children, so a variant can't set it",
                child.target, variant.block
            )));
        }
    }

    let allowed = exposed_fields_by_index(schema, msg_idx)?;
    if let Some(exposed_by) = variant.exposed_by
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

fn fill_child(
    schema: &Schema,
    result: &mut DynamicMessage,
    child: &ChildInput<'_>,
    source: &str,
) -> Result<(), ParamError> {
    let pool = schema.pool();
    let md = pool.message(result.message_index());
    let where_str = format!("{source}, children: {}", child.field);

    let Some(fd) = md
        .field_by_name(child.field)
        .filter(|f| f.name() == child.field)
    else {
        let names: Vec<&str> = md.fields().iter().map(|f| f.name()).collect();
        return Err(ParamError::new(format!(
            "{where_str}: {} has no field {} (its fields: {})",
            md.full_name(),
            ledare_literals::quoted(child.field),
            names.join(", ")
        )));
    };

    let field_msg_idx = match fd.kind() {
        FieldKind::Singular(SingularKind::Message(sub_idx)) => sub_idx,
        FieldKind::List(_) | FieldKind::Map { .. } => {
            return Err(ParamError::new(format!(
                "{where_str}: a child fills in a field that is one message, its \
                 parameters, not a repeated field or a map"
            )));
        }
        FieldKind::Singular(_) => {
            return Err(ParamError::new(format!(
                "{where_str}: a child fills in a field that is one message, its \
                 parameters, not a scalar"
            )));
        }
    };

    let expected_type = pool.message(field_msg_idx).full_name();
    if expected_type != child.message_type {
        return Err(match child.reference {
            Some(reference) => ParamError::new(format!(
                "{where_str}: a {expected_type}, but {}'s generator, {reference}, takes {}",
                child.target, child.message_type
            )),
            None => ParamError::new(format!(
                "{where_str}: a {expected_type}, but {} takes {}",
                child.target, child.message_type
            )),
        });
    }

    if result.has(fd) {
        return Err(ParamError::new(format!(
            "{where_str}: the field is {}'s parameters, which the build fills in from its \
             target, so the parent's parameter file and `parameters` can't set it",
            child.target
        )));
    }

    // Set even when the child message has zero set fields (`SetInParent`),
    // because the child's field on the parent may itself be required.
    result
        .try_set(fd, Value::Message(child.message.clone()))
        .map_err(|e| ParamError::new(format!("{where_str}: {e}")))?;
    Ok(())
}

/// Merges a block's or variant's requirements from its optional file message,
/// optional inline values dict, and optional base message, running
/// `check_fields` on the final merged result.
///
/// When `base_source` is `Some(path)`, `base_msg` is also validated with
/// `check_fields` before merging (matching `requirements.py:read` and the CLI).
#[allow(clippy::too_many_arguments)]
pub fn merge_requirements(
    schema: &Schema,
    msg_full_name: &str,
    file_msg: Option<&DynamicMessage>,
    source: &str,
    values: Option<&ParamValue>,
    values_source: &str,
    base: Option<(&DynamicMessage, Option<&str>)>,
) -> Result<DynamicMessage, ParamError> {
    let msg_idx = schema.message_index(msg_full_name)?;
    let empty = DynamicMessage::new(Arc::clone(schema.pool()), msg_idx);
    let own_file = file_msg.unwrap_or(&empty);

    let mut result = match base {
        None => {
            check_quantities(schema, own_file, source, false)?;
            match values {
                Some(vals) => with_values(schema, own_file, vals, values_source)?,
                None => own_file.clone(),
            }
        }
        Some((base_msg, base_source)) => {
            if let Some(base_src) = base_source {
                check_fields(schema, base_msg, base_src)?;
            }
            let after_file = replaced(schema, base_msg, own_file, source)?;
            match values {
                Some(vals) => with_values(schema, &after_file, vals, values_source)?,
                None => after_file,
            }
        }
    };

    check_fields(schema, &result, source)?;
    // Touch result mutably? No, just return.
    let _ = &mut result;
    Ok(result)
}
