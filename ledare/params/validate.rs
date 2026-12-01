// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Validation of required fields (`LEGACY_REQUIRED` / proto2 `required`),
//! numeric field bounds (`(ledare.at_least)` / `(ledare.at_most)`), and
//! `ledare.Quantity` fields (`(ledare.dimension)`).

use std::cmp::Ordering;

use buffa::editions::FieldPresence;
use buffa_descriptor::reflect::{DynamicMessage, MapKeyRef, ReflectMessage as _, ValueRef};
use buffa_descriptor::{FieldDescriptor, FieldKind, MessageIndex, ScalarType, SingularKind};

use crate::schema::{FieldMeta, Schema};
use crate::{ParamError, QUANTITY_FULL_NAME};

/// Validates required fields, numeric range bounds, and `ledare.Quantity`
/// completeness/dimensions recursively on `msg`.
pub fn check_fields(schema: &Schema, msg: &DynamicMessage, source: &str) -> Result<(), ParamError> {
    let missing = find_initialization_errors(schema, msg)?;
    if !missing.is_empty() {
        return Err(ParamError::new(format!(
            "{source}: required fields are not set: {}",
            missing.join(", ")
        )));
    }
    let outside = outside_ranges(schema, msg)?;
    if !outside.is_empty() {
        return Err(ParamError::new(format!("{source}: {}", outside.join("; "))));
    }
    check_quantities(schema, msg, source, false)
}

/// Finds all unset required fields recursively across set singular messages,
/// repeated message elements, map message values, and set extensions, matching
/// protobuf's `FindInitializationErrors()`.
pub fn find_initialization_errors(
    schema: &Schema,
    msg: &DynamicMessage,
) -> Result<Vec<String>, ParamError> {
    let mut errors = Vec::new();
    collect_init_errors(schema, msg, "", &mut errors)?;
    Ok(errors)
}

fn format_init_map_key(key: MapKeyRef<'_>) -> String {
    // Matches `upb_FieldPath_PutMapKey` (used by Python protobuf's
    // `FindInitializationErrors()`).
    match key {
        MapKeyRef::I32(v) => format!("[{v}]"),
        MapKeyRef::I64(v) => format!("[{v}]"),
        MapKeyRef::U32(v) => format!("[{v}]"),
        MapKeyRef::U64(v) => format!("[{v}]"),
        MapKeyRef::Bool(b) => if b { "[true]" } else { "[false]" }.to_owned(),
        MapKeyRef::String(s) => format!("[\"{}\"]", s.replace('"', "\\\"")),
    }
}

fn collect_init_errors(
    schema: &Schema,
    msg: &DynamicMessage,
    prefix: &str,
    out: &mut Vec<String>,
) -> Result<(), ParamError> {
    let msg_idx = msg.message_index();
    let md = msg.message_descriptor();

    // 1. Direct required declared fields in declaration order.
    for fd in md.fields() {
        let required = schema
            .field_meta(msg_idx, fd.number())
            .is_some_and(|m| m.required);
        if required && !msg.has(fd) {
            out.push(format!("{prefix}{}", fd.name()));
        }
    }

    // 2. Recurse into set submessages: declared fields first (in ascending
    // field-number order), then extensions (in ascending field-number order),
    // matching protobuf/upb's `FindInitializationErrors()`.
    let mut declared_subs: Vec<(String, DynamicMessage)> = Vec::new();
    let mut ext_subs: Vec<(String, DynamicMessage)> = Vec::new();
    msg.for_each_set(&mut |fd, val| {
        let is_declared = md
            .field(fd.number())
            .is_some_and(|declared| std::ptr::eq(declared, fd));
        let dest = if is_declared {
            &mut declared_subs
        } else {
            &mut ext_subs
        };
        let field_name = fd.name();
        match (fd.kind(), val) {
            (FieldKind::Singular(SingularKind::Message(_)), ValueRef::Message(sub)) => {
                dest.push((format!("{prefix}{field_name}."), sub.to_dynamic()));
            }
            (FieldKind::List(SingularKind::Message(_)), ValueRef::List(list)) => {
                let mut index = 0usize;
                list.for_each(&mut |elem| {
                    if let ValueRef::Message(sub) = elem {
                        dest.push((format!("{prefix}{field_name}[{index}]."), sub.to_dynamic()));
                    }
                    index += 1;
                });
            }
            (
                FieldKind::Map {
                    value: SingularKind::Message(_),
                    ..
                },
                ValueRef::Map(map),
            ) => {
                map.for_each(&mut |k, v| {
                    if let ValueRef::Message(sub) = v {
                        let key_seg = format_init_map_key(k);
                        dest.push((format!("{prefix}{field_name}{key_seg}."), sub.to_dynamic()));
                    }
                });
            }
            _ => {}
        }
    });

    for (next_prefix, sub) in declared_subs.into_iter().chain(ext_subs) {
        collect_init_errors(schema, &sub, &next_prefix, out)?;
    }

    // 3. MessageSet extensions.
    for (ext, sub) in schema.decode_messageset_extensions(msg)? {
        let short_name = ext.full_name.rsplit('.').next().unwrap_or(&ext.full_name);
        let next_prefix = format!("{prefix}{short_name}.");
        collect_init_errors(schema, &sub, &next_prefix, out)?;
    }

    Ok(())
}

/// Numeric value read for range checking, preserving exact integer vs double
/// formatting and comparisons.
#[derive(Clone, Copy, Debug)]
enum NumericValue {
    I64(i64),
    U64(u64),
    F64(f64),
}

impl NumericValue {
    fn format_number(self) -> String {
        match self {
            Self::I64(v) => v.to_string(),
            Self::U64(v) => v.to_string(),
            Self::F64(v) => format_f64_number(v),
        }
    }

    /// True when `bound <= self` (false if `bound` or `self` is NaN).
    fn ge_bound(self, bound: f64) -> bool {
        if bound.is_nan() {
            return false;
        }
        match self {
            Self::F64(v) => !v.is_nan() && bound <= v,
            Self::I64(v) => cmp_i64_f64(v, bound).is_some_and(|ord| ord != Ordering::Less),
            Self::U64(v) => cmp_u64_f64(v, bound).is_some_and(|ord| ord != Ordering::Less),
        }
    }

    /// True when `self <= bound` (false if `bound` or `self` is NaN).
    fn le_bound(self, bound: f64) -> bool {
        if bound.is_nan() {
            return false;
        }
        match self {
            Self::F64(v) => !v.is_nan() && v <= bound,
            Self::I64(v) => cmp_i64_f64(v, bound).is_some_and(|ord| ord != Ordering::Greater),
            Self::U64(v) => cmp_u64_f64(v, bound).is_some_and(|ord| ord != Ordering::Greater),
        }
    }
}

/// Exact comparison between an `i64` and a non-NaN `f64`, matching Python's
/// `int` vs `float` comparison.
fn cmp_i64_f64(n: i64, f: f64) -> Option<Ordering> {
    if f.is_nan() {
        return None;
    }
    if f.is_infinite() {
        return Some(if f.is_sign_positive() {
            Ordering::Less
        } else {
            Ordering::Greater
        });
    }
    // 2^63 is exact in f64; every i64 lies in [-2^63, 2^63 - 1].
    const TWO_63: f64 = 9_223_372_036_854_775_808.0; // 2^63
    if f >= TWO_63 {
        return Some(Ordering::Less);
    }
    if f < -TWO_63 {
        return Some(Ordering::Greater);
    }
    let trunc = f.trunc();
    let f_int = trunc as i64;
    match n.cmp(&f_int) {
        Ordering::Equal => {
            let frac = f - trunc;
            if frac > 0.0 {
                Some(Ordering::Less)
            } else if frac < 0.0 {
                Some(Ordering::Greater)
            } else {
                Some(Ordering::Equal)
            }
        }
        other => Some(other),
    }
}

/// Exact comparison between a `u64` and a non-NaN `f64`, matching Python's
/// `int` vs `float` comparison.
fn cmp_u64_f64(n: u64, f: f64) -> Option<Ordering> {
    if f.is_nan() {
        return None;
    }
    if f.is_infinite() {
        return Some(if f.is_sign_positive() {
            Ordering::Less
        } else {
            Ordering::Greater
        });
    }
    const TWO_64: f64 = 18_446_744_073_709_551_616.0; // 2^64
    if f >= TWO_64 {
        return Some(Ordering::Less);
    }
    if f < 0.0 {
        return Some(Ordering::Greater);
    }
    let trunc = f.trunc();
    let f_uint = trunc as u64;
    match n.cmp(&f_uint) {
        Ordering::Equal => {
            let frac = f - trunc;
            if frac > 0.0 {
                Some(Ordering::Less)
            } else {
                Some(Ordering::Equal)
            }
        }
        other => Some(other),
    }
}

/// Formats a double matching Python's `parameters._number(value)`:
/// integer-valued finite doubles format whole, others via Python `repr`.
#[must_use]
pub fn format_f64_number(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 {
        if value == 0.0 {
            return "0".to_owned();
        }
        return format!("{value:.0}");
    }
    ledare_literals::float(value)
}

fn is_bounded_scalar(st: ScalarType) -> bool {
    matches!(
        st,
        ScalarType::Int32
            | ScalarType::Sint32
            | ScalarType::Sfixed32
            | ScalarType::Int64
            | ScalarType::Sint64
            | ScalarType::Sfixed64
            | ScalarType::Uint32
            | ScalarType::Fixed32
            | ScalarType::Uint64
            | ScalarType::Fixed64
            | ScalarType::Double
    )
}

fn field_supports_bounds(kind: FieldKind) -> bool {
    match kind {
        FieldKind::Singular(SingularKind::Scalar(st))
        | FieldKind::List(SingularKind::Scalar(st)) => is_bounded_scalar(st),
        _ => false,
    }
}

fn parse_proto_f64(s: &str) -> f64 {
    match s.trim() {
        "inf" | "+inf" | "infinity" | "+infinity" => f64::INFINITY,
        "-inf" | "-infinity" => f64::NEG_INFINITY,
        "nan" | "-nan" | "+nan" => f64::NAN,
        other => other.parse().unwrap_or(0.0),
    }
}

fn default_numeric_value(st: ScalarType, default_text: Option<&str>) -> NumericValue {
    match st {
        ScalarType::Int32 | ScalarType::Sint32 | ScalarType::Sfixed32 => {
            let v = default_text
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            NumericValue::I64(i64::from(v))
        }
        ScalarType::Int64 | ScalarType::Sint64 | ScalarType::Sfixed64 => {
            let v = default_text
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);
            NumericValue::I64(v)
        }
        ScalarType::Uint32 | ScalarType::Fixed32 => {
            let v = default_text
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0);
            NumericValue::U64(u64::from(v))
        }
        ScalarType::Uint64 | ScalarType::Fixed64 => {
            let v = default_text
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            NumericValue::U64(v)
        }
        ScalarType::Double => {
            let v = default_text.map_or(0.0, parse_proto_f64);
            NumericValue::F64(v)
        }
        _ => NumericValue::F64(0.0),
    }
}

fn value_ref_to_numeric(val: ValueRef<'_>) -> NumericValue {
    match val {
        ValueRef::I32(v) => NumericValue::I64(i64::from(v)),
        ValueRef::I64(v) => NumericValue::I64(v),
        ValueRef::U32(v) => NumericValue::U64(u64::from(v)),
        ValueRef::U64(v) => NumericValue::U64(v),
        ValueRef::F64(v) => NumericValue::F64(v),
        _ => NumericValue::F64(0.0),
    }
}

/// Checks `(ledare.at_least)` and `(ledare.at_most)` on all numeric fields of
/// `msg` and its set nested messages.
///
/// Returns an `Err` immediately (without a source prefix) if any field of a
/// non-bounded type carries `(ledare.at_least)` or `(ledare.at_most)`.
/// Otherwise returns the list of out-of-range violation descriptions.
pub fn outside_ranges(schema: &Schema, msg: &DynamicMessage) -> Result<Vec<String>, ParamError> {
    let mut violations = Vec::new();
    collect_outside_ranges(schema, msg, "", &mut violations)?;
    Ok(violations)
}

fn collect_outside_ranges(
    schema: &Schema,
    msg: &DynamicMessage,
    path: &str,
    out: &mut Vec<String>,
) -> Result<(), ParamError> {
    let msg_idx = msg.message_index();
    let md = msg.message_descriptor();

    for fd in md.fields() {
        let where_path = if path.is_empty() {
            fd.name().to_owned()
        } else {
            format!("{path}.{}", fd.name())
        };
        let meta = schema.field_meta(msg_idx, fd.number());
        let least = meta.and_then(|m| m.at_least);
        let most = meta.and_then(|m| m.at_most);
        let bounded = least.is_some() || most.is_some();

        if bounded && !field_supports_bounds(fd.kind()) {
            return Err(ParamError::new(format!(
                "{}.{}: (ledare.at_least) and (ledare.at_most) bound integer and double fields only",
                md.full_name(),
                fd.name()
            )));
        }

        match fd.kind() {
            FieldKind::Map { .. } => continue,
            FieldKind::List(SingularKind::Message(_)) => {
                if let ValueRef::List(list) = msg.get(fd) {
                    let mut subs = Vec::with_capacity(list.len());
                    list.for_each(&mut |elem| {
                        if let ValueRef::Message(sub) = elem {
                            subs.push(sub.to_dynamic());
                        }
                    });
                    for (index, sub) in subs.into_iter().enumerate() {
                        collect_outside_ranges(
                            schema,
                            &sub,
                            &format!("{where_path}[{index}]"),
                            out,
                        )?;
                    }
                }
                continue;
            }
            FieldKind::Singular(SingularKind::Message(_)) => {
                if msg.has(fd)
                    && let ValueRef::Message(sub) = msg.get(fd)
                {
                    let sub_dyn = sub.to_dynamic();
                    collect_outside_ranges(schema, &sub_dyn, &where_path, out)?;
                }
                continue;
            }
            _ => {}
        }

        if !bounded {
            continue;
        }
        if fd.oneof_index().is_some() && !msg.has(fd) {
            continue;
        }

        let unset = fd.presence() != FieldPresence::Implicit && !msg.has(fd);
        match fd.kind() {
            FieldKind::List(SingularKind::Scalar(_)) => {
                if let ValueRef::List(list) = msg.get(fd) {
                    let mut index = 0usize;
                    list.for_each(&mut |elem| {
                        let num = value_ref_to_numeric(elem);
                        check_numeric_bounds(
                            &format!("{where_path}[{index}]"),
                            num,
                            false,
                            least,
                            most,
                            out,
                        );
                        index += 1;
                    });
                }
            }
            FieldKind::Singular(SingularKind::Scalar(st)) => {
                let num = if msg.has(fd) {
                    value_ref_to_numeric(msg.get(fd))
                } else {
                    let default_text = meta.and_then(|m| m.default_text.as_deref());
                    default_numeric_value(st, default_text)
                };
                check_numeric_bounds(&where_path, num, unset, least, most, out);
            }
            _ => {}
        }
    }
    Ok(())
}

fn check_numeric_bounds(
    at: &str,
    number: NumericValue,
    unset: bool,
    least: Option<f64>,
    most: Option<f64>,
    out: &mut Vec<String>,
) {
    let suffix = if unset { " (not set)" } else { "" };
    let said = format!("{at} is {}{suffix}", number.format_number());
    if let Some(least_val) = least
        && !number.ge_bound(least_val)
    {
        out.push(format!(
            "{said}, but must be at least {}",
            format_f64_number(least_val)
        ));
    }
    if let Some(most_val) = most
        && !number.le_bound(most_val)
    {
        out.push(format!(
            "{said}, but must be at most {}",
            format_f64_number(most_val)
        ));
    }
}

/// Validates every `ledare.Quantity` field on `msg` recursively across
/// singular fields, repeated fields, map values, and set extensions (including
/// MessageSet extensions).
///
/// With `whole = true`, reports missing `value`/`unit` using override wording
/// ("is overridden without ...: a quantity is set whole, its value with its
/// unit").
pub fn check_quantities(
    schema: &Schema,
    msg: &DynamicMessage,
    source: &str,
    whole: bool,
) -> Result<(), ParamError> {
    let mut problems = Vec::new();
    collect_quantity_problems(schema, msg, "", whole, &mut problems)?;
    if !problems.is_empty() {
        return Err(ParamError::new(format!(
            "{source}: {}",
            problems.join("; ")
        )));
    }
    Ok(())
}

/// Validates and returns the `(ledare.dimension)` option of a `Quantity` field.
/// Returns `Err` immediately (without a source prefix) if missing or invalid.
pub(crate) fn field_dimension<'a>(
    field_full_name: &str,
    meta: Option<&'a FieldMeta>,
) -> Result<&'a str, ParamError> {
    let Some(dimension) = meta.and_then(|m| m.dimension.as_deref()) else {
        return Err(ParamError::new(format!(
            "{field_full_name}: a Quantity field states its dimension, \
             [(ledare.dimension) = \"V/V\"], or \"any\""
        )));
    };
    quantity::check_dimension(dimension)
        .map_err(|err| ParamError::new(format!("{field_full_name}: {err}")))?;
    Ok(dimension)
}

pub(crate) fn is_quantity_message(schema: &Schema, msg_idx: MessageIndex) -> bool {
    schema.pool().message(msg_idx).full_name() == QUANTITY_FULL_NAME
}

pub(crate) fn format_map_key_python_repr(key: MapKeyRef<'_>) -> String {
    match key {
        MapKeyRef::Bool(b) => if b { "True" } else { "False" }.to_owned(),
        MapKeyRef::I32(v) => v.to_string(),
        MapKeyRef::I64(v) => v.to_string(),
        MapKeyRef::U32(v) => v.to_string(),
        MapKeyRef::U64(v) => v.to_string(),
        MapKeyRef::String(s) => ledare_literals::quoted(s),
    }
}

fn collect_quantity_problems(
    schema: &Schema,
    msg: &DynamicMessage,
    path: &str,
    whole: bool,
    out: &mut Vec<String>,
) -> Result<(), ParamError> {
    let pool = schema.pool();
    let msg_idx = msg.message_index();
    let md = msg.message_descriptor();

    // 1. Declared fields in declaration order (checks `(ledare.dimension)` on
    // every declared Quantity field even when unset, matching `quantity.py`).
    for fd in md.fields() {
        let where_path = if path.is_empty() {
            fd.name().to_owned()
        } else {
            format!("{path}.{}", fd.name())
        };
        let full_field_name = format!("{}.{}", md.full_name(), fd.name());
        let meta = schema.field_meta(msg_idx, fd.number());
        check_field_quantities(
            schema,
            msg,
            fd,
            &where_path,
            &full_field_name,
            meta,
            false,
            whole,
            out,
        )?;
    }

    // 2. Set non-MessageSet extensions in ascending field-number order.
    let mut set_exts: Vec<(&FieldDescriptor, String, Option<&FieldMeta>)> = Vec::new();
    msg.for_each_set(&mut |fd, _| {
        let is_declared = md
            .field(fd.number())
            .is_some_and(|declared| std::ptr::eq(declared, fd));
        if !is_declared && let Some(ext) = pool.extension_for(msg_idx, fd.number()) {
            set_exts.push((
                ext.field(),
                ext.full_name().to_owned(),
                schema.field_meta(msg_idx, fd.number()),
            ));
        }
    });
    for (fd, ext_full_name, meta) in set_exts {
        let seg = format!("[{ext_full_name}]");
        let where_path = if path.is_empty() {
            seg
        } else {
            format!("{path}.{seg}")
        };
        check_field_quantities(
            schema,
            msg,
            fd,
            &where_path,
            &ext_full_name,
            meta,
            true,
            whole,
            out,
        )?;
    }

    // 3. Set MessageSet extensions in ascending type_id order.
    for (ext, sub) in schema.decode_messageset_extensions(msg)? {
        let where_path = if path.is_empty() {
            ext.bracketed_name.clone()
        } else {
            format!("{path}.{}", ext.bracketed_name)
        };
        if is_quantity_message(schema, ext.message_idx) {
            let dimension = field_dimension(&ext.full_name, Some(&ext.meta))?;
            check_single_quantity(&sub, dimension, &where_path, whole, out);
        } else {
            collect_quantity_problems(schema, &sub, &where_path, whole, out)?;
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn check_field_quantities(
    schema: &Schema,
    msg: &DynamicMessage,
    fd: &FieldDescriptor,
    where_path: &str,
    field_full_name: &str,
    meta: Option<&FieldMeta>,
    is_extension: bool,
    whole: bool,
    out: &mut Vec<String>,
) -> Result<(), ParamError> {
    match fd.kind() {
        FieldKind::Map {
            value: SingularKind::Message(val_idx),
            ..
        } => {
            let is_qty = is_quantity_message(schema, val_idx);
            let dimension = if is_qty {
                field_dimension(field_full_name, meta)?
            } else {
                ""
            };
            if let ValueRef::Map(map) = msg.get(fd) {
                let mut entries: Vec<(String, DynamicMessage)> = Vec::with_capacity(map.len());
                map.for_each(&mut |k, v| {
                    if let ValueRef::Message(sub) = v {
                        let at = format!("{where_path}[{}]", format_map_key_python_repr(k));
                        entries.push((at, sub.to_dynamic()));
                    }
                });
                for (at, sub) in entries {
                    if is_qty {
                        check_single_quantity(&sub, dimension, &at, whole, out);
                    } else {
                        collect_quantity_problems(schema, &sub, &at, whole, out)?;
                    }
                }
            }
        }
        FieldKind::List(SingularKind::Message(elem_idx)) => {
            let is_qty = is_quantity_message(schema, elem_idx);
            let dimension = if is_qty {
                field_dimension(field_full_name, meta)?
            } else {
                ""
            };
            if let ValueRef::List(list) = msg.get(fd) {
                let mut items: Vec<(String, DynamicMessage)> = Vec::with_capacity(list.len());
                let mut idx = 0usize;
                list.for_each(&mut |elem| {
                    if let ValueRef::Message(sub) = elem {
                        items.push((format!("{where_path}[{idx}]"), sub.to_dynamic()));
                    }
                    idx += 1;
                });
                for (at, sub) in items {
                    if is_qty {
                        check_single_quantity(&sub, dimension, &at, whole, out);
                    } else {
                        collect_quantity_problems(schema, &sub, &at, whole, out)?;
                    }
                }
            }
        }
        FieldKind::Singular(SingularKind::Message(sub_idx)) => {
            let is_qty = is_quantity_message(schema, sub_idx);
            let dimension = if is_qty {
                field_dimension(field_full_name, meta)?
            } else {
                ""
            };
            let present = is_extension || msg.has(fd);
            if present && let ValueRef::Message(sub) = msg.get(fd) {
                let sub_dyn = sub.to_dynamic();
                if is_qty {
                    check_single_quantity(&sub_dyn, dimension, where_path, whole, out);
                } else {
                    collect_quantity_problems(schema, &sub_dyn, where_path, whole, out)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn check_single_quantity(
    qty: &DynamicMessage,
    dimension: &str,
    where_path: &str,
    whole: bool,
    out: &mut Vec<String>,
) {
    let md = qty.message_descriptor();
    let value_fd = md.field(1);
    let unit_fd = md.field(2);
    let has_value = value_fd.is_some_and(|f| qty.has(f));
    let has_unit = unit_fd.is_some_and(|f| qty.has(f));

    let mut missing = Vec::new();
    if !has_value {
        missing.push("its value");
    }
    if !has_unit {
        missing.push("its unit");
    }
    if !missing.is_empty() {
        let without = missing.join(" and ");
        if whole {
            out.push(format!(
                "{where_path} is overridden without {without}: a quantity is set whole, \
                 its value with its unit"
            ));
        } else {
            out.push(format!("{where_path} is a quantity without {without}"));
        }
        return;
    }

    let unit = unit_fd
        .and_then(|f| match qty.get(f) {
            ValueRef::String(s) => Some(s),
            _ => None,
        })
        .unwrap_or("");
    if let Err(err) = quantity::of_dimension(unit, dimension) {
        out.push(format!("{where_path}: {err}"));
    }
}
