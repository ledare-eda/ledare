// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic protobuf textproto rendering for canonical `.txtpb` views
//! and single-field inline detail snippets.

use std::fmt::Write as _;

use buffa_descriptor::reflect::{DynamicMessage, MapKey, MapKeyRef, ReflectMessage, ValueRef};
use buffa_descriptor::{DescriptorPool, FieldDescriptor, FieldKind, ScalarType, SingularKind};

use crate::schema::{FieldRef, MessageSetExtInfo, SchemaIndex, field_display_label};

const ONE_LINE_LIMIT: usize = 104;

/// Formats a floating-point number with exact round-trip precision so distinct
/// numeric values never collapse into identical strings, switching to clean
/// scientific notation for very large or tiny magnitudes.
#[must_use]
pub fn format_num_compact(val: f64, is_float32: bool) -> String {
    if val.is_nan() {
        return "nan".to_owned();
    }
    if val.is_infinite() {
        return if val.is_sign_positive() {
            "inf".to_owned()
        } else {
            "-inf".to_owned()
        };
    }
    if val == 0.0 {
        return if val.is_sign_negative() {
            "-0".to_owned()
        } else {
            "0".to_owned()
        };
    }
    if val.fract() == 0.0 && val.abs() < 1e15 {
        return (val as i64).to_string();
    }
    let abs = val.abs();
    let use_sci = abs >= 1e16 || (abs > 0.0 && abs < 1e-4);
    if is_float32 {
        let v32 = val as f32;
        if use_sci {
            format_sci(format!("{v32:e}"))
        } else {
            v32.to_string()
        }
    } else if use_sci {
        format_sci(format!("{val:e}"))
    } else {
        val.to_string()
    }
}

fn format_sci(s: String) -> String {
    if let Some((mantissa, exp)) = s.split_once('e') {
        if let Some(rest) = exp.strip_prefix('-') {
            if rest.len() == 1 {
                format!("{mantissa}e-0{rest}")
            } else {
                s
            }
        } else if exp.len() == 1 {
            format!("{mantissa}e+0{exp}")
        } else {
            format!("{mantissa}e+{exp}")
        }
    } else {
        s
    }
}

/// Formats `bytes` using protobuf textproto double-quoted C-escaping.
#[must_use]
pub fn format_bytes_textproto(raw: &[u8]) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for &b in raw {
        match b {
            0x5C => out.push_str("\\\\"),
            0x22 => out.push_str("\\\""),
            0x0A => out.push_str("\\n"),
            0x0D => out.push_str("\\r"),
            0x09 => out.push_str("\\t"),
            0x20..=0x7E => out.push(b as char),
            _ => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out.push('"');
    out
}

/// Formats a UTF-8 protobuf `string` using textproto double-quoted escaping
/// (preserving valid printable UTF-8 as `text_format.MessageToString` does).
#[must_use]
pub fn format_string_textproto(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7F => {
                let _ = write!(out, "\\{:03o}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Formats a [`MapKey`] as a human-readable key string.
#[must_use]
pub fn format_map_key(key: &MapKey) -> String {
    format_map_key_ref(key.as_ref())
}

/// Formats a [`MapKeyRef`] as a human-readable key string.
#[must_use]
pub fn format_map_key_ref(key: MapKeyRef<'_>) -> String {
    match key {
        MapKeyRef::Bool(b) => if b { "true" } else { "false" }.to_owned(),
        MapKeyRef::I32(v) => v.to_string(),
        MapKeyRef::I64(v) => v.to_string(),
        MapKeyRef::U32(v) => v.to_string(),
        MapKeyRef::U64(v) => v.to_string(),
        MapKeyRef::String(s) => s.to_owned(),
    }
}

fn format_map_key_textproto(key: MapKeyRef<'_>) -> String {
    match key {
        MapKeyRef::Bool(b) => if b { "true" } else { "false" }.to_owned(),
        MapKeyRef::I32(v) => v.to_string(),
        MapKeyRef::I64(v) => v.to_string(),
        MapKeyRef::U32(v) => v.to_string(),
        MapKeyRef::U64(v) => v.to_string(),
        MapKeyRef::String(s) => format_string_textproto(s),
    }
}

fn format_singular_value_textproto(
    pool: &DescriptorPool,
    kind: SingularKind,
    val: ValueRef<'_>,
) -> String {
    match (kind, val) {
        (SingularKind::Scalar(ScalarType::Bool), ValueRef::Bool(b)) => {
            if b { "true" } else { "false" }.to_owned()
        }
        (SingularKind::Scalar(_), ValueRef::I32(v)) => v.to_string(),
        (SingularKind::Scalar(_), ValueRef::I64(v)) => v.to_string(),
        (SingularKind::Scalar(_), ValueRef::U32(v)) => v.to_string(),
        (SingularKind::Scalar(_), ValueRef::U64(v)) => v.to_string(),
        (SingularKind::Scalar(ScalarType::Float), ValueRef::F32(v)) => {
            format_num_compact(f64::from(v), true)
        }
        (SingularKind::Scalar(ScalarType::Double), ValueRef::F64(v)) => {
            format_num_compact(v, false)
        }
        (SingularKind::Scalar(ScalarType::String), ValueRef::String(s)) => {
            format_string_textproto(s)
        }
        (SingularKind::Scalar(ScalarType::Bytes), ValueRef::Bytes(b)) => format_bytes_textproto(b),
        (SingularKind::Enum(enum_idx), ValueRef::EnumNumber(n)) => pool
            .enumeration(enum_idx)
            .value(n)
            .map_or_else(|| n.to_string(), |ev| ev.name().to_owned()),
        _ => String::new(),
    }
}

fn write_indent(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push_str("  ");
    }
}

fn format_message_body(
    schema: &SchemaIndex,
    msg: &DynamicMessage,
    one_line: bool,
    indent: usize,
    out: &mut String,
) {
    let mut first = true;

    msg.for_each_set(&mut |fd, val| {
        let label = field_display_label(msg, fd);
        format_field_value(schema, label, fd, val, one_line, indent, &mut first, out);
    });
    if let Ok(ms_exts) = schema.decode_messageset_extensions(msg) {
        for (ext, sub) in ms_exts {
            format_message_entry(
                schema,
                &ext.display_key,
                &sub,
                one_line,
                indent,
                &mut first,
                out,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn format_field_value(
    schema: &SchemaIndex,
    label: &str,
    fd: &FieldDescriptor,
    val: ValueRef<'_>,
    one_line: bool,
    indent: usize,
    first: &mut bool,
    out: &mut String,
) {
    let pool = schema.pool();
    match (fd.kind(), val) {
        (FieldKind::Singular(SingularKind::Message(_)), ValueRef::Message(sub)) => {
            let sub_dyn = sub.to_dynamic();
            format_message_entry(schema, label, &sub_dyn, one_line, indent, first, out);
        }
        (FieldKind::Singular(sk), v) => {
            let formatted = format_singular_value_textproto(pool, sk, v);
            format_scalar_entry(label, &formatted, one_line, indent, first, out);
        }
        (FieldKind::List(SingularKind::Message(_)), ValueRef::List(list)) => {
            list.for_each(&mut |elem| {
                if let ValueRef::Message(sub) = elem {
                    let sub_dyn = sub.to_dynamic();
                    format_message_entry(schema, label, &sub_dyn, one_line, indent, first, out);
                }
            });
        }
        (FieldKind::List(sk), ValueRef::List(list)) => {
            list.for_each(&mut |elem| {
                let formatted = format_singular_value_textproto(pool, sk, elem);
                format_scalar_entry(label, &formatted, one_line, indent, first, out);
            });
        }
        (
            FieldKind::Map {
                value: val_kind, ..
            },
            ValueRef::Map(map),
        ) => {
            // `MapValue` iterates in sorted `MapKey` order.
            map.for_each(&mut |k, v| {
                if one_line {
                    if !*first {
                        out.push(' ');
                    }
                    *first = false;
                    let key_str = format_map_key_textproto(k);
                    match (val_kind, v) {
                        (SingularKind::Message(_), ValueRef::Message(sub)) => {
                            let sub_dyn = sub.to_dynamic();
                            let mut inner = String::new();
                            format_message_body(schema, &sub_dyn, true, 0, &mut inner);
                            if inner.is_empty() {
                                let _ = write!(out, "{label} {{ key: {key_str} value {{}} }}");
                            } else {
                                let _ =
                                    write!(out, "{label} {{ key: {key_str} value {{ {inner} }} }}");
                            }
                        }
                        (sk, sv) => {
                            let val_str = format_singular_value_textproto(pool, sk, sv);
                            let _ = write!(out, "{label} {{ key: {key_str} value: {val_str} }}");
                        }
                    }
                } else {
                    *first = false;
                    write_indent(out, indent);
                    let _ = writeln!(out, "{label} {{");
                    write_indent(out, indent + 1);
                    let _ = writeln!(out, "key: {}", format_map_key_textproto(k));
                    match (val_kind, v) {
                        (SingularKind::Message(_), ValueRef::Message(sub)) => {
                            let sub_dyn = sub.to_dynamic();
                            let mut inner = String::new();
                            format_message_body(schema, &sub_dyn, false, indent + 2, &mut inner);
                            write_indent(out, indent + 1);
                            out.push_str("value {\n");
                            out.push_str(&inner);
                            write_indent(out, indent + 1);
                            out.push_str("}\n");
                        }
                        (sk, sv) => {
                            write_indent(out, indent + 1);
                            let _ = writeln!(
                                out,
                                "value: {}",
                                format_singular_value_textproto(pool, sk, sv)
                            );
                        }
                    }
                    write_indent(out, indent);
                    out.push_str("}\n");
                }
            });
        }
        _ => {}
    }
}

fn format_scalar_entry(
    label: &str,
    formatted: &str,
    one_line: bool,
    indent: usize,
    first: &mut bool,
    out: &mut String,
) {
    if one_line {
        if !*first {
            out.push(' ');
        }
        *first = false;
        let _ = write!(out, "{label}: {formatted}");
    } else {
        *first = false;
        write_indent(out, indent);
        let _ = writeln!(out, "{label}: {formatted}");
    }
}

fn format_message_entry(
    schema: &SchemaIndex,
    label: &str,
    sub: &DynamicMessage,
    one_line: bool,
    indent: usize,
    first: &mut bool,
    out: &mut String,
) {
    if one_line {
        if !*first {
            out.push(' ');
        }
        *first = false;
        let mut inner = String::new();
        format_message_body(schema, sub, true, 0, &mut inner);
        if inner.is_empty() {
            let _ = write!(out, "{label} {{}}");
        } else {
            let _ = write!(out, "{label} {{ {inner} }}");
        }
    } else {
        *first = false;
        write_indent(out, indent);
        let _ = writeln!(out, "{label} {{");
        format_message_body(schema, sub, false, indent + 1, out);
        write_indent(out, indent);
        out.push_str("}\n");
    }
}

/// Renders `msg` in textproto format (`one_line = true` or multi-line).
#[must_use]
pub fn format_message_textproto(
    schema: &SchemaIndex,
    msg: &DynamicMessage,
    one_line: bool,
) -> String {
    let mut out = String::new();
    format_message_body(schema, msg, one_line, 0, &mut out);
    out
}

/// Renders `msg` as canonical textproto with `# proto-file:` and
/// `# proto-message:` headers for the `.txtpb` source tab.
#[must_use]
pub fn format_canonical_txtpb(
    schema: &SchemaIndex,
    msg: &DynamicMessage,
    proto_file: &str,
) -> String {
    let full_name = msg.message_descriptor().full_name();
    let body = format_message_textproto(schema, msg, false);
    format!("# proto-file: {proto_file}\n# proto-message: {full_name}\n\n{body}")
}

/// Canonical one-field textproto snippet for `field` on `msg` (one line if
/// `<= 104` chars, otherwise multi-line).
#[must_use]
pub fn single_field_raw(schema: &SchemaIndex, msg: &DynamicMessage, field: FieldRef<'_>) -> String {
    let fd = field.descriptor();
    if !msg.has(fd) {
        return String::new();
    }
    let val = msg.get(fd);
    let label = field.key();

    let mut one_line = String::new();
    let mut first = true;
    format_field_value(schema, label, fd, val, true, 0, &mut first, &mut one_line);
    let one_line_trimmed = one_line.trim();
    if one_line_trimmed.chars().count() <= ONE_LINE_LIMIT {
        return one_line_trimmed.to_owned();
    }

    let mut multi = String::new();
    let mut first_multi = true;
    let val_multi = msg.get(fd);
    format_field_value(
        schema,
        label,
        fd,
        val_multi,
        false,
        0,
        &mut first_multi,
        &mut multi,
    );
    multi.trim().to_owned()
}

/// Canonical one-field textproto snippet for a set MessageSet extension
/// (one line if `<= 104` chars, otherwise multi-line).
#[must_use]
pub fn single_messageset_ext_raw(
    schema: &SchemaIndex,
    ext: &MessageSetExtInfo,
    sub: &DynamicMessage,
) -> String {
    let mut one_line = String::new();
    let mut first = true;
    format_message_entry(
        schema,
        &ext.display_key,
        sub,
        true,
        0,
        &mut first,
        &mut one_line,
    );
    let one_line_trimmed = one_line.trim();
    if one_line_trimmed.chars().count() <= ONE_LINE_LIMIT {
        return one_line_trimmed.to_owned();
    }

    let mut multi = String::new();
    let mut first_multi = true;
    format_message_entry(
        schema,
        &ext.display_key,
        sub,
        false,
        0,
        &mut first_multi,
        &mut multi,
    );
    multi.trim().to_owned()
}
