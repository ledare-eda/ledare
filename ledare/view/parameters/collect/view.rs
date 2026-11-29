// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Builds structured `MessageView` / `FieldView` trees, typed Ledare values,
//! and base-vs-variant diffs from decoded [`DynamicMessage`] instances.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use buffa::editions::FieldPresence;
use buffa_descriptor::reflect::{DynamicMessage, MapKey, ReflectMessage, Value, ValueRef};
use buffa_descriptor::{DescriptorPool, FieldDescriptor, FieldKind, ScalarType, SingularKind};
use file_format::{LengthError, length_nm};
use parameters_view_rust_proto::ledare::view::parameters::{
    ChildBlockValue, EdgePinEntry, EdgePinsValue, FieldDiff, FieldOrigin, FieldView, LengthValue,
    LifetimeValue, MapEntry, MapValue, MatchLevelValue, MessageView, MosfetSizeValue,
    NestedMessageValue, NoMatchedEnclosuresEntry, NoMatchedEnclosuresListValue, OriginKind,
    QuantityValue, RatioValue, RepeatedNestedValue, RepeatedScalarValue, ScalarValue,
    SingleCutsEntry, SingleCutsListValue, field_view, scalar_value,
};

use crate::origins::{Origin, compute_origins};
use crate::schema::{FieldMeta, FieldRef, SchemaIndex};
use crate::textproto::{
    format_bytes_textproto, format_map_key, format_message_textproto, format_num_compact,
    single_field_raw, single_messageset_ext_raw,
};
use crate::{Node, display_label};

const MOSFET_SIZE: &str = "ledare.MosfetSize";
const QUANTITY: &str = "ledare.Quantity";
const LENGTH: &str = "ledare.Length";
const RATIO: &str = "ledare.Ratio";
const LIFETIME: &str = "ledare.Lifetime";
const MATCH_LEVEL: &str = "ledare.MatchGroup.Level";
const EDGE_PIN: &str = "ledare.EdgePin";
const SINGLE_CUTS: &str = "ledare.SingleCuts";
const NO_MATCHED_ENCLOSURES: &str = "ledare.NoMatchedEnclosures";

/// True when `full_name` is one of Ledare's atomic leaf message types whose
/// sub-fields are treated as one field for provenance tracking.
#[must_use]
pub fn is_atomic_message(full_name: &str) -> bool {
    matches!(
        full_name,
        MOSFET_SIZE
            | QUANTITY
            | LENGTH
            | RATIO
            | LIFETIME
            | EDGE_PIN
            | SINGLE_CUTS
            | NO_MATCHED_ENCLOSURES
    )
}

fn parse_proto_float(s: &str) -> f64 {
    match s.trim() {
        "inf" | "+inf" | "infinity" | "+infinity" => f64::INFINITY,
        "-inf" | "-infinity" => f64::NEG_INFINITY,
        "nan" | "-nan" | "+nan" => f64::NAN,
        other => other.parse().unwrap_or(0.0),
    }
}

fn unescape_c_bytes(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 1;
            match bytes[i] {
                b'a' => {
                    out.push(0x07);
                    i += 1;
                }
                b'b' => {
                    out.push(0x08);
                    i += 1;
                }
                b'f' => {
                    out.push(0x0C);
                    i += 1;
                }
                b'n' => {
                    out.push(b'\n');
                    i += 1;
                }
                b'r' => {
                    out.push(b'\r');
                    i += 1;
                }
                b't' => {
                    out.push(b'\t');
                    i += 1;
                }
                b'v' => {
                    out.push(0x0B);
                    i += 1;
                }
                b'\\' => {
                    out.push(b'\\');
                    i += 1;
                }
                b'\'' => {
                    out.push(b'\'');
                    i += 1;
                }
                b'"' => {
                    out.push(b'"');
                    i += 1;
                }
                b'x' => {
                    i += 1;
                    let start = i;
                    while i < bytes.len() && i - start < 2 && bytes[i].is_ascii_hexdigit() {
                        i += 1;
                    }
                    if let Ok(hex_str) = std::str::from_utf8(&bytes[start..i])
                        && let Ok(v) = u8::from_str_radix(hex_str, 16)
                    {
                        out.push(v);
                    }
                }
                c if (b'0'..=b'7').contains(&c) => {
                    let start = i;
                    while i < bytes.len() && i - start < 3 && (b'0'..=b'7').contains(&bytes[i]) {
                        i += 1;
                    }
                    if let Ok(oct_str) = std::str::from_utf8(&bytes[start..i])
                        && let Ok(v) = u8::from_str_radix(oct_str, 8)
                    {
                        out.push(v);
                    }
                }
                other => {
                    out.push(other);
                    i += 1;
                }
            }
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

/// Reads the effective scalar/enum [`Value`] of `fd` on `msg`, applying any
/// declared proto `[default = ...]` (or first enum value for closed enums) when
/// `fd` is unset.
fn effective_scalar_value(
    msg: &DynamicMessage,
    fd: &FieldDescriptor,
    default_text: Option<&str>,
) -> Value {
    if msg.has(fd) {
        return msg.get(fd).to_owned();
    }
    if let Some(def) = default_text {
        return match fd.kind() {
            FieldKind::Singular(SingularKind::Scalar(st)) => match st {
                ScalarType::Bool => Value::Bool(def == "true"),
                ScalarType::Int32 | ScalarType::Sint32 | ScalarType::Sfixed32 => {
                    Value::I32(def.parse().unwrap_or(0))
                }
                ScalarType::Int64 | ScalarType::Sint64 | ScalarType::Sfixed64 => {
                    Value::I64(def.parse().unwrap_or(0))
                }
                ScalarType::Uint32 | ScalarType::Fixed32 => Value::U32(def.parse().unwrap_or(0)),
                ScalarType::Uint64 | ScalarType::Fixed64 => Value::U64(def.parse().unwrap_or(0)),
                ScalarType::Float => Value::F32(parse_proto_float(def) as f32),
                ScalarType::Double => Value::F64(parse_proto_float(def)),
                ScalarType::String => Value::String(def.to_owned()),
                ScalarType::Bytes => Value::Bytes(unescape_c_bytes(def)),
            },
            FieldKind::Singular(SingularKind::Enum(enum_idx)) => {
                let ed = msg.pool().enumeration(enum_idx);
                let num = ed
                    .value_by_name(def)
                    .map(|ev| ev.number())
                    .or_else(|| def.parse::<i32>().ok())
                    .unwrap_or(0);
                Value::EnumNumber(num)
            }
            _ => msg.get(fd).to_owned(),
        };
    }
    if let FieldKind::Singular(SingularKind::Enum(enum_idx)) = fd.kind() {
        let ed = msg.pool().enumeration(enum_idx);
        if let Some(first) = ed.values().first() {
            return Value::EnumNumber(first.number());
        }
    }
    msg.get(fd).to_owned()
}

fn read_submessage(msg: &DynamicMessage, field_name: &str) -> Option<DynamicMessage> {
    let fd = msg
        .message_descriptor()
        .field_by_name(field_name)
        .filter(|f| f.name() == field_name)?;
    if !msg.has(fd) {
        return None;
    }
    match msg.get(fd) {
        ValueRef::Message(sub) => Some(sub.to_dynamic()),
        _ => None,
    }
}

fn read_f64_field(msg: &DynamicMessage, field_name: &str) -> f64 {
    let Some(fd) = msg
        .message_descriptor()
        .field_by_name(field_name)
        .filter(|f| f.name() == field_name)
    else {
        return 0.0;
    };
    match msg.get(fd) {
        ValueRef::F64(v) => v,
        ValueRef::F32(v) => f64::from(v),
        _ => 0.0,
    }
}

fn read_i32_field_with_default(
    msg: &DynamicMessage,
    field_name: &str,
    default: i32,
) -> (i32, bool) {
    let Some(fd) = msg
        .message_descriptor()
        .field_by_name(field_name)
        .filter(|f| f.name() == field_name)
    else {
        return (default, true);
    };
    if !msg.has(fd) {
        return (default, true);
    }
    let val = match msg.get(fd) {
        ValueRef::I32(v) => v,
        _ => default,
    };
    (val, false)
}

fn read_i64_field(msg: &DynamicMessage, field_name: &str) -> i64 {
    let Some(fd) = msg
        .message_descriptor()
        .field_by_name(field_name)
        .filter(|f| f.name() == field_name)
    else {
        return 0;
    };
    match msg.get(fd) {
        ValueRef::I64(v) => v,
        ValueRef::I32(v) => i64::from(v),
        _ => 0,
    }
}

fn read_string_field(msg: &DynamicMessage, field_name: &str) -> String {
    let Some(fd) = msg
        .message_descriptor()
        .field_by_name(field_name)
        .filter(|f| f.name() == field_name)
    else {
        return String::new();
    };
    match msg.get(fd) {
        ValueRef::String(s) => s.to_owned(),
        _ => String::new(),
    }
}

fn read_repeated_string_field(msg: &DynamicMessage, field_name: &str) -> Vec<String> {
    let Some(fd) = msg
        .message_descriptor()
        .field_by_name(field_name)
        .filter(|f| f.name() == field_name)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let ValueRef::List(list) = msg.get(fd) {
        list.for_each(&mut |elem| {
            if let ValueRef::String(s) = elem {
                out.push(s.to_owned());
            }
        });
    }
    out
}

fn read_repeated_f64_field(msg: &DynamicMessage, field_name: &str) -> Vec<f64> {
    let Some(fd) = msg
        .message_descriptor()
        .field_by_name(field_name)
        .filter(|f| f.name() == field_name)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let ValueRef::List(list) = msg.get(fd) {
        list.for_each(&mut |elem| match elem {
            ValueRef::F64(v) => out.push(v),
            ValueRef::F32(v) => out.push(f64::from(v)),
            _ => {}
        });
    }
    out
}

/// Validates a `ledare.Length` via `file_format::length::length_nm`, returning
/// `(nm, given_in_nm, invalid_display)`.
fn parse_length_nm(length_msg: Option<&DynamicMessage>) -> (Option<i64>, bool, String) {
    let Some(msg) = length_msg else {
        return (None, true, "(unset length)".to_owned());
    };
    let given_in_nm = msg
        .message_descriptor()
        .field_by_name("nm")
        .is_some_and(|fd| msg.has(fd));
    match length_nm(msg) {
        Ok(nm) => (Some(nm), given_in_nm, String::new()),
        Err(LengthError::NoValue) => (None, true, "(unset length)".to_owned()),
        Err(
            LengthError::NotFinite(um) | LengthError::NotWhole(um) | LengthError::Beyond64Bits(um),
        ) => (
            None,
            false,
            format!("{} \u{b5}m (invalid length)", format_num_compact(um, false)),
        ),
    }
}

fn format_length_summary(length_msg: Option<&DynamicMessage>) -> String {
    let (nm, gnm, invalid) = parse_length_nm(length_msg);
    match nm {
        Some(v) => view_common::display::length_nm(v, gnm),
        None => invalid,
    }
}

fn scalar_values_equal(va: &Value, vb: &Value) -> bool {
    match (va, vb) {
        (Value::F32(a), Value::F32(b)) => (a.is_nan() && b.is_nan()) || a == b,
        (Value::F64(a), Value::F64(b)) => (a.is_nan() && b.is_nan()) || a == b,
        _ => va == vb,
    }
}

fn singular_type_label(pool: &DescriptorPool, kind: SingularKind) -> String {
    match kind {
        SingularKind::Message(idx) => pool.message(idx).full_name().to_owned(),
        SingularKind::Enum(idx) => {
            let ed = pool.enumeration(idx);
            let full = ed.full_name();
            if full == MATCH_LEVEL {
                MATCH_LEVEL.to_owned()
            } else {
                let short = full.rsplit('.').next().unwrap_or(full);
                format!("{short} (enum)")
            }
        }
        SingularKind::Scalar(st) => match st {
            ScalarType::Double => "double",
            ScalarType::Float => "float",
            ScalarType::Int64 => "int64",
            ScalarType::Uint64 => "uint64",
            ScalarType::Int32 => "int32",
            ScalarType::Uint32 => "uint32",
            ScalarType::Sint32 => "sint32",
            ScalarType::Sint64 => "sint64",
            ScalarType::Fixed32 => "fixed32",
            ScalarType::Fixed64 => "fixed64",
            ScalarType::Sfixed32 => "sfixed32",
            ScalarType::Sfixed64 => "sfixed64",
            ScalarType::Bool => "bool",
            ScalarType::String => "string",
            ScalarType::Bytes => "bytes",
        }
        .to_owned(),
    }
}

fn field_type_label(pool: &DescriptorPool, fd: &FieldDescriptor) -> String {
    match fd.kind() {
        FieldKind::Singular(sk) => singular_type_label(pool, sk),
        FieldKind::List(sk) => format!("repeated {}", singular_type_label(pool, sk)),
        FieldKind::Map { key, value } => format!(
            "map<{}, {}>",
            singular_type_label(pool, SingularKind::Scalar(key)),
            singular_type_label(pool, value)
        ),
    }
}

fn populate_scalar(pool: &DescriptorPool, kind: SingularKind, val: &Value) -> ScalarValue {
    match (kind, val) {
        (SingularKind::Enum(enum_idx), Value::EnumNumber(n)) => {
            let display = pool
                .enumeration(enum_idx)
                .value(*n)
                .map_or_else(|| n.to_string(), |ev| ev.name().to_owned());
            ScalarValue {
                kind: scalar_value::Kind::SCALAR_ENUM.into(),
                display,
                ..Default::default()
            }
        }
        (SingularKind::Scalar(ScalarType::Bool), Value::Bool(b)) => ScalarValue {
            kind: scalar_value::Kind::SCALAR_BOOL.into(),
            display: if *b { "true" } else { "false" }.to_owned(),
            ..Default::default()
        },
        (SingularKind::Scalar(ScalarType::Float), Value::F32(v)) => ScalarValue {
            kind: scalar_value::Kind::SCALAR_DOUBLE.into(),
            display: format_num_compact(f64::from(*v), true),
            ..Default::default()
        },
        (SingularKind::Scalar(ScalarType::Double), Value::F64(v)) => ScalarValue {
            kind: scalar_value::Kind::SCALAR_DOUBLE.into(),
            display: format_num_compact(*v, false),
            ..Default::default()
        },
        (SingularKind::Scalar(ScalarType::String), Value::String(s)) => ScalarValue {
            kind: scalar_value::Kind::SCALAR_STRING.into(),
            display: s.clone(),
            ..Default::default()
        },
        (SingularKind::Scalar(ScalarType::Bytes), Value::Bytes(b)) => ScalarValue {
            kind: scalar_value::Kind::SCALAR_BYTES.into(),
            display: format_bytes_textproto(b),
            ..Default::default()
        },
        (_, Value::I32(v)) => ScalarValue {
            kind: scalar_value::Kind::SCALAR_INT.into(),
            display: v.to_string(),
            ..Default::default()
        },
        (_, Value::I64(v)) => ScalarValue {
            kind: scalar_value::Kind::SCALAR_INT.into(),
            display: v.to_string(),
            ..Default::default()
        },
        (_, Value::U32(v)) => ScalarValue {
            kind: scalar_value::Kind::SCALAR_INT.into(),
            display: v.to_string(),
            ..Default::default()
        },
        (_, Value::U64(v)) => ScalarValue {
            kind: scalar_value::Kind::SCALAR_INT.into(),
            display: v.to_string(),
            ..Default::default()
        },
        _ => ScalarValue::default(),
    }
}

fn map_entries_vec(msg: &DynamicMessage, fd: &FieldDescriptor) -> Vec<(MapKey, Value)> {
    let mut out = Vec::new();
    if let ValueRef::Map(map) = msg.get(fd) {
        map.for_each(&mut |k, v| out.push((k.to_owned(), v.to_owned())));
    }
    out
}

fn map_entry_compact(schema: &SchemaIndex, val_kind: SingularKind, val: &Value) -> String {
    match (val_kind, val) {
        (SingularKind::Message(_), Value::Message(sub)) => {
            let s = format_message_textproto(schema, sub, true);
            let trimmed = s.trim();
            if trimmed.is_empty() {
                "{}".to_owned()
            } else {
                trimmed.to_owned()
            }
        }
        (sk, v) => populate_scalar(schema.pool(), sk, v).display,
    }
}

fn map_diff_summaries(
    schema: &SchemaIndex,
    base_msg: &DynamicMessage,
    msg: &DynamicMessage,
    fd: &FieldDescriptor,
    val_kind: SingularKind,
) -> Result<(String, String), String> {
    let ma_vec = map_entries_vec(base_msg, fd);
    let mb_vec = map_entries_vec(msg, fd);
    let ma: HashMap<&MapKey, &Value> = ma_vec.iter().map(|(k, v)| (k, v)).collect();
    let mb: HashMap<&MapKey, &Value> = mb_vec.iter().map(|(k, v)| (k, v)).collect();
    const MAX_SHOWN: usize = 3;

    let fmt_entries = |entries: &[(MapKey, Value)]| -> String {
        let mut items: Vec<String> = entries
            .iter()
            .take(MAX_SHOWN)
            .map(|(k, v)| {
                format!(
                    "{}: {}",
                    format_map_key(k),
                    map_entry_compact(schema, val_kind, v)
                )
            })
            .collect();
        if entries.len() > MAX_SHOWN {
            items.push(format!("(+{} more)", entries.len() - MAX_SHOWN));
        }
        items.join(", ")
    };

    if ma_vec.is_empty() {
        return Ok(("(empty)".to_owned(), fmt_entries(&mb_vec)));
    }
    if mb_vec.is_empty() {
        return Ok((fmt_entries(&ma_vec), "(empty)".to_owned()));
    }

    let mut all_keys: BTreeSet<&MapKey> = BTreeSet::new();
    for (k, _) in &ma_vec {
        all_keys.insert(k);
    }
    for (k, _) in &mb_vec {
        all_keys.insert(k);
    }

    let mut changed_keys: Vec<&MapKey> = Vec::new();
    for k in all_keys {
        match (ma.get(k), mb.get(k)) {
            (Some(va), Some(vb)) => match (va, vb) {
                (Value::Message(sub_a), Value::Message(sub_b)) => {
                    if !messages_equal(schema, sub_a, sub_b)? {
                        changed_keys.push(k);
                    }
                }
                _ => {
                    if !scalar_values_equal(va, vb) {
                        changed_keys.push(k);
                    }
                }
            },
            _ => changed_keys.push(k),
        }
    }

    let mut old_parts: Vec<String> = changed_keys
        .iter()
        .take(MAX_SHOWN)
        .map(|k| match ma.get(k) {
            Some(v) => format!(
                "{}: {}",
                format_map_key(k),
                map_entry_compact(schema, val_kind, v)
            ),
            None => format!("{}: (unset)", format_map_key(k)),
        })
        .collect();
    let mut new_parts: Vec<String> = changed_keys
        .iter()
        .take(MAX_SHOWN)
        .map(|k| match mb.get(k) {
            Some(v) => format!(
                "{}: {}",
                format_map_key(k),
                map_entry_compact(schema, val_kind, v)
            ),
            None => format!("{}: (unset)", format_map_key(k)),
        })
        .collect();
    if changed_keys.len() > MAX_SHOWN {
        let more = format!("(+{} more)", changed_keys.len() - MAX_SHOWN);
        old_parts.push(more.clone());
        new_parts.push(more);
    }
    Ok((old_parts.join(", "), new_parts.join(", ")))
}

fn singular_message_summary(schema: &SchemaIndex, full: &str, sub: &DynamicMessage) -> String {
    if full == MOSFET_SIZE {
        let (nf, _) = read_i32_field_with_default(sub, "fingers", 1);
        let (m, _) = read_i32_field_with_default(sub, "multiplier", 1);
        let w = read_submessage(sub, "w");
        let l = read_submessage(sub, "l");
        let mut parts = vec![
            format!("W={}", format_length_summary(w.as_ref())),
            format!("L={}", format_length_summary(l.as_ref())),
        ];
        if nf != 1 {
            parts.push(format!("nf={nf}"));
        }
        if m != 1 {
            parts.push(format!("m={m}"));
        }
        return parts.join(", ");
    }
    if full == QUANTITY {
        let v = read_f64_field(sub, "value");
        let u = read_string_field(sub, "unit");
        return format!("{} {u}", format_num_compact(v, false));
    }
    if full == LENGTH {
        return format_length_summary(Some(sub));
    }
    if full == RATIO {
        let num = read_i64_field(sub, "numerator");
        let den = read_i64_field(sub, "denominator");
        return format!("{num} : {den}");
    }
    if full == LIFETIME {
        let temp = match read_submessage(sub, "temperature") {
            Some(t) => format!(
                "{} {}",
                format_num_compact(read_f64_field(&t, "value"), false),
                read_string_field(&t, "unit")
            ),
            None => "?".to_owned(),
        };
        let scales: Vec<String> = read_repeated_f64_field(sub, "supply_scales")
            .into_iter()
            .map(|s| format!("{}x", format_num_compact(s, false)))
            .collect();
        return format!("{temp}; [{}]", scales.join(", "));
    }
    let text = format_message_textproto(schema, sub, true);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        "{}".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn field_summary(
    schema: &SchemaIndex,
    msg: &DynamicMessage,
    field: FieldRef<'_>,
    meta: &FieldMeta,
) -> String {
    let fd = field.descriptor();
    let pool = msg.pool();
    match fd.kind() {
        FieldKind::Map { .. } => {
            let entries = map_entries_vec(msg, fd);
            if entries.is_empty() {
                return "(empty)".to_owned();
            }
            let unit = if entries.len() == 1 {
                "entry"
            } else {
                "entries"
            };
            format!("{} {unit}", entries.len())
        }
        FieldKind::List(elem_kind) => {
            let mut items = Vec::new();
            if let ValueRef::List(list) = msg.get(fd) {
                list.for_each(&mut |e| items.push(e.to_owned()));
            }
            if items.is_empty() {
                return "(empty)".to_owned();
            }
            if let SingularKind::Message(sub_idx) = elem_kind {
                let full = pool.message(sub_idx).full_name();
                if full == EDGE_PIN {
                    let parts: Vec<String> = items
                        .iter()
                        .filter_map(|it| match it {
                            Value::Message(pin) => {
                                let port = read_string_field(pin, "port");
                                let at = read_submessage(pin, "at");
                                Some(format!("{port} @ {}", format_length_summary(at.as_ref())))
                            }
                            _ => None,
                        })
                        .collect();
                    return parts.join(", ");
                }
                if full == SINGLE_CUTS {
                    let unit = if items.len() == 1 { "entry" } else { "entries" };
                    return format!("{} {unit}", items.len());
                }
                if full == NO_MATCHED_ENCLOSURES {
                    if items.len() == 1
                        && let Value::Message(first) = &items[0]
                        && read_repeated_string_field(first, "devices").is_empty()
                    {
                        return "1 entry (all matched devices)".to_owned();
                    }
                    let unit = if items.len() == 1 { "entry" } else { "entries" };
                    return format!("{} {unit}", items.len());
                }
            }
            let unit = if items.len() == 1 { "item" } else { "items" };
            format!("{} {unit}", items.len())
        }
        FieldKind::Singular(SingularKind::Message(sub_idx)) => {
            if !msg.has(fd) {
                return "(unset)".to_owned();
            }
            let ValueRef::Message(sub_ref) = msg.get(fd) else {
                return "(unset)".to_owned();
            };
            let sub = sub_ref.to_dynamic();
            let full = pool.message(sub_idx).full_name();
            singular_message_summary(schema, full, &sub)
        }
        FieldKind::Singular(sk) => {
            let is_set = msg.has(fd);
            let has_presence = fd.presence() != FieldPresence::Implicit;
            if !is_set {
                if field.is_extension() || fd.oneof_index().is_some() {
                    return "(unset)".to_owned();
                }
                if meta.default_text.is_none() && has_presence {
                    if matches!(sk, SingularKind::Scalar(ScalarType::Bool)) {
                        return "false (default)".to_owned();
                    }
                    return "(unset)".to_owned();
                }
            }
            let val = effective_scalar_value(msg, fd, meta.default_text.as_deref());
            let suffix = if !is_set && (meta.default_text.is_some() || !has_presence) {
                " (default)"
            } else {
                ""
            };
            match (sk, val) {
                (SingularKind::Enum(enum_idx), Value::EnumNumber(n)) => {
                    let name = pool
                        .enumeration(enum_idx)
                        .value(n)
                        .map_or_else(|| n.to_string(), |ev| ev.name().to_owned());
                    format!("{name}{suffix}")
                }
                (SingularKind::Scalar(ScalarType::Bool), Value::Bool(b)) => {
                    format!("{}{suffix}", if b { "true" } else { "false" })
                }
                (SingularKind::Scalar(ScalarType::Float), Value::F32(v)) => {
                    format!("{}{suffix}", format_num_compact(f64::from(v), true))
                }
                (SingularKind::Scalar(ScalarType::Double), Value::F64(v)) => {
                    format!("{}{suffix}", format_num_compact(v, false))
                }
                (SingularKind::Scalar(ScalarType::String), Value::String(s)) => {
                    format!("\"{s}\"{suffix}")
                }
                (SingularKind::Scalar(ScalarType::Bytes), Value::Bytes(b)) => {
                    format!("{}{suffix}", format_bytes_textproto(&b))
                }
                (_, Value::I32(v)) => format!("{v}{suffix}"),
                (_, Value::I64(v)) => format!("{v}{suffix}"),
                (_, Value::U32(v)) => format!("{v}{suffix}"),
                (_, Value::U64(v)) => format!("{v}{suffix}"),
                _ => suffix.to_owned(),
            }
        }
    }
}

fn messages_equal(
    schema: &SchemaIndex,
    a: &DynamicMessage,
    b: &DynamicMessage,
) -> Result<bool, String> {
    if a.message_index() != b.message_index() {
        return Ok(false);
    }
    let desc = a.message_descriptor();
    let full_name = desc.full_name();
    for fd in desc.fields() {
        let default_text = schema
            .field_meta(full_name, fd.name())
            .and_then(|m| m.default_text.as_deref());
        if !fields_equal(schema, a, b, FieldRef::Declared(fd), default_text)? {
            return Ok(false);
        }
    }
    for ext in a.pool().extensions_of(a.message_index()) {
        if a.has(ext.field()) || b.has(ext.field()) {
            let default_text = schema
                .field_meta(full_name, ext.json_key())
                .and_then(|m| m.default_text.as_deref());
            if !fields_equal(schema, a, b, FieldRef::Extension(ext), default_text)? {
                return Ok(false);
            }
        }
    }
    if schema.is_message_set(full_name) {
        let ms_a = schema.decode_messageset_extensions(a)?;
        let ms_b = schema.decode_messageset_extensions(b)?;
        if ms_a.len() != ms_b.len() {
            return Ok(false);
        }
        for ((ea, sa), (eb, sb)) in ms_a.iter().zip(ms_b.iter()) {
            if ea.number != eb.number || !messages_equal(schema, sa, sb)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn fields_equal(
    schema: &SchemaIndex,
    a: &DynamicMessage,
    b: &DynamicMessage,
    field: FieldRef<'_>,
    default_text: Option<&str>,
) -> Result<bool, String> {
    let fd = field.descriptor();
    match fd.kind() {
        FieldKind::Map {
            value: val_kind, ..
        } => {
            let ma = map_entries_vec(a, fd);
            let mb = map_entries_vec(b, fd);
            if ma.len() != mb.len() {
                return Ok(false);
            }
            for ((ka, va), (kb, vb)) in ma.iter().zip(mb.iter()) {
                if ka != kb {
                    return Ok(false);
                }
                let eq = match (val_kind, va, vb) {
                    (SingularKind::Message(_), Value::Message(sa), Value::Message(sb)) => {
                        messages_equal(schema, sa, sb)?
                    }
                    _ => scalar_values_equal(va, vb),
                };
                if !eq {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        FieldKind::List(elem_kind) => {
            let mut va = Vec::new();
            let mut vb = Vec::new();
            if let ValueRef::List(la) = a.get(fd) {
                la.for_each(&mut |e| va.push(e.to_owned()));
            }
            if let ValueRef::List(lb) = b.get(fd) {
                lb.for_each(&mut |e| vb.push(e.to_owned()));
            }
            if va.len() != vb.len() {
                return Ok(false);
            }
            for (xa, xb) in va.iter().zip(vb.iter()) {
                let eq = match (elem_kind, xa, xb) {
                    (SingularKind::Message(_), Value::Message(sa), Value::Message(sb)) => {
                        messages_equal(schema, sa, sb)?
                    }
                    _ => scalar_values_equal(xa, xb),
                };
                if !eq {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        FieldKind::Singular(sk) => {
            let has_presence = field.is_extension() || fd.presence() != FieldPresence::Implicit;
            if has_presence {
                let ha = a.has(fd);
                let hb = b.has(fd);
                if ha != hb {
                    return Ok(false);
                }
                if !ha {
                    return Ok(true);
                }
            }
            match sk {
                SingularKind::Message(_) => match (a.get(fd), b.get(fd)) {
                    (ValueRef::Message(sa), ValueRef::Message(sb)) => {
                        messages_equal(schema, &sa.to_dynamic(), &sb.to_dynamic())
                    }
                    _ => Ok(true),
                },
                _ => {
                    let va = effective_scalar_value(a, fd, default_text);
                    let vb = effective_scalar_value(b, fd, default_text);
                    Ok(scalar_values_equal(&va, &vb))
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn populate_singular_message_value(
    schema: &SchemaIndex,
    nodes: &HashMap<String, Node>,
    node_block: &str,
    m_full: &str,
    sub: &DynamicMessage,
    sub_base_owned: Option<&DynamicMessage>,
    origins: &HashMap<String, Origin>,
    is_requirements: bool,
    ambiguous_blocks: &HashSet<String>,
    field_path: &str,
) -> Result<field_view::Value, String> {
    if m_full == MOSFET_SIZE {
        let w = read_submessage(sub, "w");
        let l = read_submessage(sub, "l");
        let (w_nm, w_gnm, w_invalid) = parse_length_nm(w.as_ref());
        let (l_nm, l_gnm, l_invalid) = parse_length_nm(l.as_ref());
        let (fingers, fingers_default) = read_i32_field_with_default(sub, "fingers", 1);
        let (multiplier, multiplier_default) = read_i32_field_with_default(sub, "multiplier", 1);
        return Ok(field_view::Value::MosfetSize(Box::new(MosfetSizeValue {
            w_nm: w_nm.unwrap_or(0),
            w_given_in_nm: w_gnm,
            l_nm: l_nm.unwrap_or(0),
            l_given_in_nm: l_gnm,
            fingers,
            fingers_default,
            multiplier,
            multiplier_default,
            w_invalid_display: w_invalid,
            l_invalid_display: l_invalid,
            ..Default::default()
        })));
    }
    if m_full == QUANTITY {
        return Ok(field_view::Value::Quantity(Box::new(QuantityValue {
            value: read_f64_field(sub, "value"),
            unit: read_string_field(sub, "unit"),
            ..Default::default()
        })));
    }
    if m_full == LENGTH {
        let (nm, gnm, invalid) = parse_length_nm(Some(sub));
        return Ok(field_view::Value::Length(Box::new(LengthValue {
            nm: nm.unwrap_or(0),
            given_in_nm: gnm,
            invalid_display: invalid,
            ..Default::default()
        })));
    }
    if m_full == RATIO {
        return Ok(field_view::Value::Ratio(Box::new(RatioValue {
            numerator: read_i64_field(sub, "numerator"),
            denominator: read_i64_field(sub, "denominator"),
            ..Default::default()
        })));
    }
    if m_full == LIFETIME {
        let temperature = read_submessage(sub, "temperature").map(|t| QuantityValue {
            value: read_f64_field(&t, "value"),
            unit: read_string_field(&t, "unit"),
            ..Default::default()
        });
        return Ok(field_view::Value::Lifetime(Box::new(LifetimeValue {
            temperature: temperature.into(),
            supply_scales: read_repeated_f64_field(sub, "supply_scales"),
            ..Default::default()
        })));
    }
    let (sub_view, _) = build_message_view(
        schema,
        nodes,
        node_block,
        sub,
        sub_base_owned,
        origins,
        is_requirements,
        ambiguous_blocks,
        field_path,
    )?;
    Ok(field_view::Value::NestedMessage(Box::new(
        NestedMessageValue {
            message: Some(sub_view).into(),
            ..Default::default()
        },
    )))
}

/// Builds [`MessageView`] and returns `(view, changed_field_count)`.
#[allow(clippy::too_many_arguments)]
pub fn build_message_view(
    schema: &SchemaIndex,
    nodes: &HashMap<String, Node>,
    node_block: &str,
    msg: &DynamicMessage,
    base_msg: Option<&DynamicMessage>,
    origins: &HashMap<String, Origin>,
    is_requirements: bool,
    ambiguous_blocks: &HashSet<String>,
    path_prefix: &str,
) -> Result<(MessageView, i32), String> {
    let pool = msg.pool();
    let desc = msg.message_descriptor();
    let full_name = desc.full_name();
    let short_name = full_name.rsplit('.').next().unwrap_or(full_name);
    let proto_file = schema.file_name_for_message(full_name);

    let mut view = MessageView {
        full_name: full_name.to_owned(),
        short_name: short_name.to_owned(),
        proto_file: proto_file.to_owned(),
        doc: schema.msg_doc(full_name).to_owned(),
        ..Default::default()
    };

    let node = nodes
        .get(node_block)
        .ok_or_else(|| format!("node {node_block:?} missing from CollectManifest"))?;
    let mut changed_count: i32 = 0;

    // Declared fields in proto declaration order, followed by set extensions
    // (on `msg` or `base_msg`) sorted by `(number, full_name)`.
    let mut ordered_fields: Vec<FieldRef<'_>> =
        desc.fields().iter().map(FieldRef::Declared).collect();
    let mut exts: Vec<_> = pool
        .extensions_of(msg.message_index())
        .filter(|ext| msg.has(ext.field()) || base_msg.is_some_and(|bm| bm.has(ext.field())))
        .collect();
    exts.sort_by(|a, b| {
        (a.field().number(), a.full_name()).cmp(&(b.field().number(), b.full_name()))
    });
    ordered_fields.extend(exts.into_iter().map(FieldRef::Extension));

    let empty_meta = FieldMeta::default();

    for field in ordered_fields {
        let fd = field.descriptor();
        let display_name = field.key();
        let meta = schema
            .field_meta(full_name, display_name)
            .unwrap_or(&empty_meta);
        let field_path = if path_prefix.is_empty() {
            display_name.to_owned()
        } else {
            format!("{path_prefix}.{display_name}")
        };
        let is_repeated = matches!(fd.kind(), FieldKind::List(_) | FieldKind::Map { .. });

        let mut fv = FieldView {
            name: display_name.to_owned(),
            number: fd.number(),
            type_name: field_type_label(pool, fd),
            required: meta.required,
            repeated: is_repeated,
            variant_api: meta.variant_api,
            dimension: meta.dimension.clone(),
            at_least: meta.at_least,
            at_most: meta.at_most,
            default_text: meta.default_text.clone().unwrap_or_default(),
            doc: meta.doc.clone(),
            ..Default::default()
        };

        // Child block field?
        let child_target = if !field.is_extension() && !is_requirements && path_prefix.is_empty() {
            node.children.get(fd.name()).map(String::as_str)
        } else {
            None
        };
        if let (Some(child_key), FieldKind::Singular(SingularKind::Message(sub_idx))) =
            (child_target, fd.kind())
        {
            let child_node = nodes
                .get(child_key)
                .ok_or_else(|| format!("child node {child_key:?} missing from CollectManifest"))?;
            let child_full_name = pool.message(sub_idx).full_name();
            let child_msg = match msg.get(fd) {
                ValueRef::Message(sub) => sub.to_dynamic(),
                _ => DynamicMessage::new(Arc::clone(pool), sub_idx),
            };
            let child_base_msg = if let Some(base_key) = &child_node.variant_of {
                let base_node = nodes
                    .get(base_key)
                    .ok_or_else(|| format!("child base node {base_key:?} missing"))?;
                let bytes = std::fs::read(&base_node.parameters_binary)
                    .map_err(|e| format!("{}: {e}", base_node.parameters_binary.display()))?;
                Some(schema.decode_message(child_full_name, &bytes)?)
            } else {
                None
            };
            let child_origins = compute_origins(
                schema,
                nodes,
                child_key,
                child_full_name,
                false,
                ambiguous_blocks,
            )?;
            let (child_view, child_changed) = build_message_view(
                schema,
                nodes,
                child_key,
                &child_msg,
                child_base_msg.as_ref(),
                &child_origins,
                false,
                ambiguous_blocks,
                "",
            )?;
            let child_label = display_label(child_node, ambiguous_blocks).to_owned();
            let (variant_of, variant_of_name) = if let Some(base_key) = &child_node.variant_of {
                let base_node = nodes
                    .get(base_key)
                    .ok_or_else(|| format!("child base node {base_key:?} missing"))?;
                (
                    display_label(base_node, ambiguous_blocks).to_owned(),
                    base_node.name.clone(),
                )
            } else {
                (String::new(), String::new())
            };

            fv.is_set = true;
            fv.is_active = true;
            fv.origin = Some(FieldOrigin {
                kind: OriginKind::ORIGIN_CHILD.into(),
                badge: child_node.name.clone(),
                location: child_label.clone(),
                ..Default::default()
            })
            .into();
            fv.raw_text = single_field_raw(schema, msg, field);
            fv.value = Some(field_view::Value::ChildBlock(Box::new(ChildBlockValue {
                target: child_label,
                name: child_node.name.clone(),
                variant_of,
                variant_of_name,
                changed_count: child_changed,
                message: Some(child_view).into(),
                probe_block: child_node.block.clone(),
                ..Default::default()
            })));
            view.fields.push(fv);
            continue;
        }

        // Determine presence and activity
        let has_presence = fd.presence() != FieldPresence::Implicit;
        let is_set = msg.has(fd);
        let in_oneof = fd.oneof_index().is_some();
        let was_active = match fd.kind() {
            FieldKind::Map { .. }
            | FieldKind::List(_)
            | FieldKind::Singular(SingularKind::Message(_)) => is_set,
            FieldKind::Singular(sk) => {
                is_set
                    || (!field.is_extension()
                        && !in_oneof
                        && (!has_presence
                            || meta.default_text.is_some()
                            || matches!(sk, SingularKind::Scalar(ScalarType::Bool))))
            }
        };

        fv.is_set = is_set;
        fv.is_active = was_active;
        fv.raw_text = single_field_raw(schema, msg, field);

        let has_diff = match base_msg {
            Some(bm) => !fields_equal(schema, msg, bm, field, meta.default_text.as_deref())?,
            None => false,
        };

        // Origin
        let origin = origins.get(&field_path);
        fv.origin = Some(
            if let Some(orig) = origin
                && (has_diff || (!orig.cleared && (is_set || (was_active && !has_presence))))
            {
                FieldOrigin {
                    kind: orig.kind.into(),
                    badge: orig.badge.clone(),
                    location: orig.location.clone(),
                    ..Default::default()
                }
            } else if was_active && !is_set {
                FieldOrigin {
                    kind: OriginKind::ORIGIN_DEFAULT.into(),
                    badge: "default".to_owned(),
                    location: "proto default".to_owned(),
                    ..Default::default()
                }
            } else if is_set {
                FieldOrigin {
                    kind: OriginKind::ORIGIN_FILE.into(),
                    badge: "file".to_owned(),
                    location: "merged parameters".to_owned(),
                    ..Default::default()
                }
            } else {
                FieldOrigin {
                    kind: OriginKind::ORIGIN_UNSET.into(),
                    badge: "unset".to_owned(),
                    location: "not set".to_owned(),
                    ..Default::default()
                }
            },
        )
        .into();

        // Base-vs-variant diff
        if has_diff && let Some(bm) = base_msg {
            changed_count += 1;
            let old_raw = single_field_raw(schema, bm, field);
            let (mut old_sum, mut new_sum) = match fd.kind() {
                FieldKind::Map {
                    value: val_kind, ..
                } => map_diff_summaries(schema, bm, msg, fd, val_kind)?,
                _ => (
                    field_summary(schema, bm, field, meta),
                    field_summary(schema, msg, field, meta),
                ),
            };
            if old_sum == new_sum && old_raw != fv.raw_text {
                old_sum = if old_raw.is_empty() {
                    "(unset)".to_owned()
                } else {
                    old_raw.clone()
                };
                new_sum = if fv.raw_text.is_empty() {
                    "(unset)".to_owned()
                } else {
                    fv.raw_text.clone()
                };
            }
            let mut diff = FieldDiff {
                old_summary: old_sum,
                new_summary: new_sum,
                old_raw,
                ..Default::default()
            };
            if let FieldKind::Singular(SingularKind::Message(sub_idx)) = fd.kind()
                && pool.message(sub_idx).full_name() == QUANTITY
            {
                if bm.has(fd)
                    && let ValueRef::Message(old_q_ref) = bm.get(fd)
                {
                    let old_q = old_q_ref.to_dynamic();
                    diff.old_quantity = Some(QuantityValue {
                        value: read_f64_field(&old_q, "value"),
                        unit: read_string_field(&old_q, "unit"),
                        ..Default::default()
                    })
                    .into();
                }
                if msg.has(fd)
                    && let ValueRef::Message(new_q_ref) = msg.get(fd)
                {
                    let new_q = new_q_ref.to_dynamic();
                    diff.new_quantity = Some(QuantityValue {
                        value: read_f64_field(&new_q, "value"),
                        unit: read_string_field(&new_q, "unit"),
                        ..Default::default()
                    })
                    .into();
                }
            }
            fv.diff = Some(diff).into();
            if !was_active {
                fv.is_active = true;
            }
        }

        if !was_active && !fv.diff.is_set() {
            view.fields.push(fv);
            continue;
        }

        // Populate structured typed value
        match fd.kind() {
            FieldKind::Map {
                value: val_kind, ..
            } => {
                let entries_raw = map_entries_vec(msg, fd);
                if !entries_raw.is_empty() {
                    let mut entries = Vec::with_capacity(entries_raw.len());
                    for (k, v) in entries_raw {
                        let key = format_map_key(&k);
                        match (val_kind, &v) {
                            (SingularKind::Message(_), Value::Message(sub)) => {
                                let (sub_view, _) = build_message_view(
                                    schema,
                                    nodes,
                                    node_block,
                                    sub,
                                    None,
                                    &HashMap::new(),
                                    is_requirements,
                                    ambiguous_blocks,
                                    &field_path,
                                )?;
                                let value_display = map_entry_compact(schema, val_kind, &v);
                                entries.push(MapEntry {
                                    key,
                                    value_display,
                                    message: Some(sub_view).into(),
                                    ..Default::default()
                                });
                            }
                            (sk, _) => {
                                let value_display = populate_scalar(pool, sk, &v).display;
                                entries.push(MapEntry {
                                    key,
                                    value_display,
                                    ..Default::default()
                                });
                            }
                        }
                    }
                    fv.value = Some(field_view::Value::MapValue(Box::new(MapValue {
                        entries,
                        ..Default::default()
                    })));
                }
            }
            FieldKind::List(elem_kind) => {
                let mut items = Vec::new();
                if let ValueRef::List(list) = msg.get(fd) {
                    list.for_each(&mut |e| items.push(e.to_owned()));
                }
                match elem_kind {
                    SingularKind::Message(sub_idx) => {
                        let m_full = pool.message(sub_idx).full_name();
                        if m_full == EDGE_PIN {
                            let mut pins = Vec::with_capacity(items.len());
                            for item in items {
                                if let Value::Message(pin) = item {
                                    let port = read_string_field(&pin, "port");
                                    let at = read_submessage(&pin, "at");
                                    let (nm, gnm, invalid) = parse_length_nm(at.as_ref());
                                    pins.push(EdgePinEntry {
                                        port,
                                        at_nm: nm.unwrap_or(0),
                                        given_in_nm: gnm,
                                        at_invalid_display: invalid,
                                        ..Default::default()
                                    });
                                }
                            }
                            fv.value = Some(field_view::Value::EdgePins(Box::new(EdgePinsValue {
                                pins,
                                ..Default::default()
                            })));
                        } else if m_full == SINGLE_CUTS {
                            let mut entries = Vec::with_capacity(items.len());
                            for item in items {
                                if let Value::Message(sc) = item {
                                    entries.push(SingleCutsEntry {
                                        nets: read_repeated_string_field(&sc, "nets"),
                                        why: read_string_field(&sc, "why"),
                                        at: read_repeated_string_field(&sc, "at"),
                                        ..Default::default()
                                    });
                                }
                            }
                            fv.value = Some(field_view::Value::SingleCuts(Box::new(
                                SingleCutsListValue {
                                    entries,
                                    ..Default::default()
                                },
                            )));
                        } else if m_full == NO_MATCHED_ENCLOSURES {
                            let mut entries = Vec::with_capacity(items.len());
                            for item in items {
                                if let Value::Message(nme) = item {
                                    entries.push(NoMatchedEnclosuresEntry {
                                        devices: read_repeated_string_field(&nme, "devices"),
                                        why: read_string_field(&nme, "why"),
                                        ..Default::default()
                                    });
                                }
                            }
                            fv.value = Some(field_view::Value::NoMatchedEnclosures(Box::new(
                                NoMatchedEnclosuresListValue {
                                    entries,
                                    ..Default::default()
                                },
                            )));
                        } else {
                            let mut sub_views = Vec::with_capacity(items.len());
                            for item in items {
                                if let Value::Message(sub) = item {
                                    let (sub_view, _) = build_message_view(
                                        schema,
                                        nodes,
                                        node_block,
                                        &sub,
                                        None,
                                        &HashMap::new(),
                                        is_requirements,
                                        ambiguous_blocks,
                                        &field_path,
                                    )?;
                                    sub_views.push(sub_view);
                                }
                            }
                            fv.value = Some(field_view::Value::RepeatedNested(Box::new(
                                RepeatedNestedValue {
                                    items: sub_views,
                                    ..Default::default()
                                },
                            )));
                        }
                    }
                    sk => {
                        let scalar_items: Vec<ScalarValue> = items
                            .iter()
                            .map(|it| populate_scalar(pool, sk, it))
                            .collect();
                        fv.value = Some(field_view::Value::RepeatedScalar(Box::new(
                            RepeatedScalarValue {
                                items: scalar_items,
                                ..Default::default()
                            },
                        )));
                    }
                }
            }
            FieldKind::Singular(SingularKind::Message(sub_idx)) => {
                if is_set && let ValueRef::Message(sub_ref) = msg.get(fd) {
                    let sub = sub_ref.to_dynamic();
                    let m_full = pool.message(sub_idx).full_name();
                    let sub_base_owned = match base_msg {
                        None => None,
                        Some(bm) if bm.has(fd) => match bm.get(fd) {
                            ValueRef::Message(b_ref) => Some(b_ref.to_dynamic()),
                            _ => None,
                        },
                        Some(_) => {
                            // Nested message first appeared in the variant:
                            // compare against an empty baseline so each
                            // populated leaf field, extension, and map gets
                            // its own diff and metadata, while an empty
                            // presence-only message keeps a parent-level diff.
                            Some(DynamicMessage::new(Arc::clone(pool), sub_idx))
                        }
                    };
                    fv.value = Some(populate_singular_message_value(
                        schema,
                        nodes,
                        node_block,
                        m_full,
                        &sub,
                        sub_base_owned.as_ref(),
                        origins,
                        is_requirements,
                        ambiguous_blocks,
                        &field_path,
                    )?);
                }
            }
            FieldKind::Singular(sk) => {
                // When an explicit-presence scalar/oneof/extension field was
                // cleared in a variant, leave `value` unset so it renders as
                // `(cleared)`.
                if is_set || (!field.is_extension() && !in_oneof && was_active) {
                    let raw_val = effective_scalar_value(msg, fd, meta.default_text.as_deref());
                    if let (SingularKind::Enum(enum_idx), Value::EnumNumber(n)) = (sk, &raw_val)
                        && pool.enumeration(enum_idx).full_name() == MATCH_LEVEL
                    {
                        let level = pool
                            .enumeration(enum_idx)
                            .value(*n)
                            .map_or_else(|| n.to_string(), |ev| ev.name().to_owned());
                        fv.value = Some(field_view::Value::MatchLevel(Box::new(MatchLevelValue {
                            level,
                            ..Default::default()
                        })));
                    } else {
                        fv.value = Some(field_view::Value::Scalar(Box::new(populate_scalar(
                            pool, sk, &raw_val,
                        ))));
                    }
                }
            }
        }

        view.fields.push(fv);
    }

    if schema.is_message_set(full_name) {
        let cur_ms: HashMap<u32, DynamicMessage> = schema
            .decode_messageset_extensions(msg)?
            .into_iter()
            .map(|(ext, sub)| (ext.number, sub))
            .collect();
        let base_ms: HashMap<u32, DynamicMessage> = match base_msg {
            Some(bm) => schema
                .decode_messageset_extensions(bm)?
                .into_iter()
                .map(|(ext, sub)| (ext.number, sub))
                .collect(),
            None => HashMap::new(),
        };

        for ext in schema.messageset_extensions_of(full_name) {
            let cur_sub = cur_ms.get(&ext.number);
            let base_sub = base_ms.get(&ext.number);
            if cur_sub.is_none() && base_sub.is_none() {
                continue;
            }
            let display_name = ext.display_key.as_str();
            let meta = schema
                .field_meta(full_name, display_name)
                .unwrap_or(&empty_meta);
            let field_path = if path_prefix.is_empty() {
                display_name.to_owned()
            } else {
                format!("{path_prefix}.{display_name}")
            };
            let is_set = cur_sub.is_some();
            let has_diff = if base_msg.is_some() {
                match (cur_sub, base_sub) {
                    (None, None) => false,
                    (Some(a), Some(b)) => !messages_equal(schema, a, b)?,
                    _ => true,
                }
            } else {
                false
            };

            let mut fv = FieldView {
                name: display_name.to_owned(),
                number: ext.number,
                type_name: ext.message_full_name.clone(),
                required: false,
                repeated: false,
                variant_api: meta.variant_api,
                dimension: meta.dimension.clone(),
                at_least: meta.at_least,
                at_most: meta.at_most,
                default_text: meta.default_text.clone().unwrap_or_default(),
                doc: meta.doc.clone(),
                is_set,
                is_active: is_set || has_diff,
                raw_text: cur_sub
                    .map(|s| single_messageset_ext_raw(schema, ext, s))
                    .unwrap_or_default(),
                ..Default::default()
            };

            let origin = origins.get(&field_path);
            fv.origin = Some(
                if let Some(orig) = origin
                    && (has_diff || (!orig.cleared && is_set))
                {
                    FieldOrigin {
                        kind: orig.kind.into(),
                        badge: orig.badge.clone(),
                        location: orig.location.clone(),
                        ..Default::default()
                    }
                } else if is_set {
                    FieldOrigin {
                        kind: OriginKind::ORIGIN_FILE.into(),
                        badge: "file".to_owned(),
                        location: "merged parameters".to_owned(),
                        ..Default::default()
                    }
                } else {
                    FieldOrigin {
                        kind: OriginKind::ORIGIN_UNSET.into(),
                        badge: "unset".to_owned(),
                        location: "not set".to_owned(),
                        ..Default::default()
                    }
                },
            )
            .into();

            if has_diff {
                changed_count += 1;
                let old_raw = base_sub
                    .map(|s| single_messageset_ext_raw(schema, ext, s))
                    .unwrap_or_default();
                let mut old_sum = base_sub.map_or_else(
                    || "(unset)".to_owned(),
                    |s| singular_message_summary(schema, &ext.message_full_name, s),
                );
                let mut new_sum = cur_sub.map_or_else(
                    || "(unset)".to_owned(),
                    |s| singular_message_summary(schema, &ext.message_full_name, s),
                );
                if old_sum == new_sum && old_raw != fv.raw_text {
                    old_sum = if old_raw.is_empty() {
                        "(unset)".to_owned()
                    } else {
                        old_raw.clone()
                    };
                    new_sum = if fv.raw_text.is_empty() {
                        "(unset)".to_owned()
                    } else {
                        fv.raw_text.clone()
                    };
                }
                let mut diff = FieldDiff {
                    old_summary: old_sum,
                    new_summary: new_sum,
                    old_raw,
                    ..Default::default()
                };
                if ext.message_full_name == QUANTITY {
                    if let Some(old_q) = base_sub {
                        diff.old_quantity = Some(QuantityValue {
                            value: read_f64_field(old_q, "value"),
                            unit: read_string_field(old_q, "unit"),
                            ..Default::default()
                        })
                        .into();
                    }
                    if let Some(new_q) = cur_sub {
                        diff.new_quantity = Some(QuantityValue {
                            value: read_f64_field(new_q, "value"),
                            unit: read_string_field(new_q, "unit"),
                            ..Default::default()
                        })
                        .into();
                    }
                }
                fv.diff = Some(diff).into();
            }

            if let Some(sub) = cur_sub {
                let sub_base_owned =
                    if base_msg.is_some() {
                        Some(base_sub.cloned().unwrap_or_else(|| {
                            DynamicMessage::new(Arc::clone(pool), ext.message_idx)
                        }))
                    } else {
                        None
                    };
                fv.value = Some(populate_singular_message_value(
                    schema,
                    nodes,
                    node_block,
                    &ext.message_full_name,
                    sub,
                    sub_base_owned.as_ref(),
                    origins,
                    is_requirements,
                    ambiguous_blocks,
                    &field_path,
                )?);
            }

            view.fields.push(fv);
        }
    }

    Ok((view, changed_count))
}
