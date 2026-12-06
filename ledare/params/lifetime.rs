// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Validation and extraction of a use's `ledare.Lifetime` from a requirements
//! message, found by field type rather than by name.

use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage as _, ValueRef};
use buffa_descriptor::{FieldKind, SingularKind};

use crate::encode::encode_deterministic;
use crate::schema::Schema;
use crate::{LIFETIME_FULL_NAME, ParamError};

/// Finds the unique top-level `ledare.Lifetime` field on `requirements`,
/// validates its presence, `temperature` (present and convertible to `"degC"`),
/// and `supply_scales` (non-empty, strictly `> 0`, no duplicates), and returns
/// the deterministic serialized `ledare.Lifetime` bytes.
pub fn extract_lifetime(
    schema: &Schema,
    requirements: &DynamicMessage,
    target: &str,
    pdk: &str,
) -> Result<Vec<u8>, ParamError> {
    let pool = schema.pool();
    let md = requirements.message_descriptor();
    let where_str = format!("{target} on {pdk}");

    let found: Vec<&buffa_descriptor::FieldDescriptor> = md
        .fields()
        .iter()
        .filter(|fd| match fd.kind() {
            FieldKind::Singular(SingularKind::Message(sub_idx))
            | FieldKind::List(SingularKind::Message(sub_idx)) => {
                pool.message(sub_idx).full_name() == LIFETIME_FULL_NAME
            }
            _ => false,
        })
        .collect();

    if found.is_empty() {
        return Err(ParamError::new(format!(
            "{where_str}: its requirements, {}, have no field of type {LIFETIME_FULL_NAME}, \
             which states the junction temperature at which its use's chip runs for its \
             lifetime and the supplies that it runs at, at which the electromigration check \
             holds its wires to their limits and the voltage check its devices to their \
             figures: add one to the message and state it in the requirements, or, if the \
             block has no DC state and no activity, say so in its target's exceptions file, \
             in the electromigration check's entry alone, whose opt-out the voltage check \
             and the other checks that read the pool follow: \
             unchecked {{ check: \"electromigration\" why: \"<why>\" }}",
            md.full_name()
        )));
    }

    if found.len() > 1 {
        let names: Vec<&str> = found.iter().map(|f| f.name()).collect();
        return Err(ParamError::new(format!(
            "{where_str}: its requirements, {}, have {} fields of type {LIFETIME_FULL_NAME}, \
             {}: a use states its lifetime once",
            md.full_name(),
            found.len(),
            names.join(", ")
        )));
    }

    let only = found[0];
    if !requirements.has(only) {
        return Err(ParamError::new(format!(
            "{where_str}: its requirements don't set {}, the junction temperature at which \
             its use's chip runs for its lifetime and the supplies that it runs at, which \
             the electromigration and voltage checks need",
            only.name()
        )));
    }

    let use_msg = match requirements.get(only) {
        ValueRef::Message(sub) => sub.to_dynamic(),
        _ => {
            return Err(ParamError::new(format!(
                "{where_str}: its requirements' {} is not a singular {LIFETIME_FULL_NAME}",
                only.name()
            )));
        }
    };

    let use_md = use_msg.message_descriptor();
    let temp_fd = use_md.field(1).ok_or_else(|| {
        ParamError::new(format!(
            "{where_str}: {LIFETIME_FULL_NAME} has no temperature field"
        ))
    })?;
    if !use_msg.has(temp_fd) {
        return Err(ParamError::new(format!(
            "{where_str}: its requirements' {} states no temperature",
            only.name()
        )));
    }

    let temp_msg = match use_msg.get(temp_fd) {
        ValueRef::Message(sub) => sub.to_dynamic(),
        _ => {
            return Err(ParamError::new(format!(
                "{where_str}: its requirements' {} states no temperature",
                only.name()
            )));
        }
    };

    let temp_md = temp_msg.message_descriptor();
    let val_fd = temp_md.field(1);
    let unit_fd = temp_md.field(2);
    if !val_fd.is_some_and(|f| temp_msg.has(f)) {
        return Err(ParamError::new(format!(
            "{where_str}: its requirements' {}.temperature: a quantity without its value",
            only.name()
        )));
    }
    if !unit_fd.is_some_and(|f| temp_msg.has(f)) {
        return Err(ParamError::new(format!(
            "{where_str}: its requirements' {}.temperature: a quantity without its unit",
            only.name()
        )));
    }
    let temp_val = match temp_msg.get(val_fd.expect("checked")) {
        ValueRef::F64(v) => v,
        _ => 0.0,
    };
    let temp_unit = match temp_msg.get(unit_fd.expect("checked")) {
        ValueRef::String(s) => s,
        _ => "",
    };
    quantity::convert(temp_val, temp_unit, "degC").map_err(|err| {
        ParamError::new(format!(
            "{where_str}: its requirements' {}.temperature: {err}",
            only.name()
        ))
    })?;

    let scales_fd = use_md.field(2).ok_or_else(|| {
        ParamError::new(format!(
            "{where_str}: {LIFETIME_FULL_NAME} has no supply_scales field"
        ))
    })?;
    let mut scales: Vec<f64> = Vec::new();
    if let ValueRef::List(list) = use_msg.get(scales_fd) {
        list.for_each(&mut |elem| {
            if let ValueRef::F64(v) = elem {
                scales.push(v);
            }
        });
    }

    if scales.is_empty() {
        return Err(ParamError::new(format!(
            "{where_str}: its requirements' {} states no supply_scales",
            only.name()
        )));
    }

    for (k, &scale) in scales.iter().enumerate() {
        if scale.is_nan() || scale <= 0.0 {
            return Err(ParamError::new(format!(
                "{where_str}: its requirements' {}.supply_scales states {}, which is no \
                 supply: each is a fraction of the nominal supply, above 0",
                only.name(),
                python_format::format_g(scale)
            )));
        }
        if scales[..k].contains(&scale) {
            return Err(ParamError::new(format!(
                "{where_str}: its requirements' {}.supply_scales states {} twice: each \
                 supply once",
                only.name(),
                python_format::format_g(scale)
            )));
        }
    }

    encode_deterministic(schema, &use_msg)
}
