// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds a spec check pool's Rust `block_under_test_rust.binpb` equal to its
//! Python `block_under_test.binpb` byte for byte, decoding both with
//! `dut.proto`'s descriptors on failure to print the first differing field's
//! path and both values (`docs/proposals/block_under_test_in_rust.md`, step 1).

use std::collections::BTreeMap;
use std::env;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, LazyLock};

use buffa::editions::FieldPresence;
use buffa_descriptor::{
    DescriptorPool, DynamicMessage, FieldDescriptor, FieldKind, MapKey, ReflectMessage as _,
    SingularKind, Value, ValueRef,
};

#[cfg(test)]
#[path = "parity_tests.rs"]
mod tests;

/// The descriptors of `dut.proto` and every file that it imports, compiled in
/// (`BUILD.bazel`'s `dut_descriptors`).
static DESCRIPTORS: &[u8] = include_bytes!(env!("DUT_DESCRIPTORS"));

static POOL: LazyLock<Arc<DescriptorPool>> = LazyLock::new(|| {
    Arc::new(
        DescriptorPool::decode_with_options(DESCRIPTORS, &build_decode::options())
            .expect("dut.proto descriptors decode"),
    )
});

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn format_bytes(bytes: &[u8]) -> String {
    if bytes.len() > 64 {
        format!("bytes(len={}, head={}...)", bytes.len(), hex(&bytes[..32]))
    } else {
        format!("bytes(len={}, hex={})", bytes.len(), hex(bytes))
    }
}

fn format_map_key(key: &MapKey) -> String {
    match key {
        MapKey::Bool(v) => v.to_string(),
        MapKey::I32(v) => v.to_string(),
        MapKey::I64(v) => v.to_string(),
        MapKey::U32(v) => v.to_string(),
        MapKey::U64(v) => v.to_string(),
        MapKey::String(s) => format!("{s:?}"),
    }
}

fn format_scalar(pool: &DescriptorPool, kind: SingularKind, value: &ValueRef<'_>) -> String {
    match value {
        ValueRef::Bool(v) => v.to_string(),
        ValueRef::I32(v) => v.to_string(),
        ValueRef::I64(v) => v.to_string(),
        ValueRef::U32(v) => v.to_string(),
        ValueRef::U64(v) => v.to_string(),
        ValueRef::F32(v) => format!("{v:?} (bits={})", hex(&v.to_le_bytes())),
        ValueRef::F64(v) => format!("{v:?} (bits={})", hex(&v.to_le_bytes())),
        ValueRef::String(v) => format!("{v:?}"),
        ValueRef::Bytes(v) => format_bytes(v),
        ValueRef::EnumNumber(n) => match kind {
            SingularKind::Enum(idx) => match pool.enumeration(idx).value(*n) {
                Some(ev) => format!("{} ({n})", ev.name()),
                None => n.to_string(),
            },
            _ => n.to_string(),
        },
        ValueRef::Message(m) => format_message(pool, &m.to_dynamic()),
        ValueRef::List(_) | ValueRef::Map(_) => "<collection>".to_owned(),
    }
}

fn format_message(pool: &DescriptorPool, msg: &DynamicMessage) -> String {
    let mut parts = Vec::new();
    let md = msg.message_descriptor();
    let mut fields: Vec<&FieldDescriptor> = md.fields().iter().collect();
    fields.sort_by_key(|f| f.number());
    for fd in fields {
        match fd.kind() {
            FieldKind::Singular(kind) => {
                if !msg.has(fd) {
                    continue;
                }
                let val = match msg.get(fd) {
                    ValueRef::Message(sub) => {
                        format!("{{{}}}", format_message(pool, &sub.to_dynamic()))
                    }
                    other => format_scalar(pool, kind, &other),
                };
                parts.push(format!("{}: {val}", fd.name()));
            }
            FieldKind::List(kind) => {
                if let ValueRef::List(list) = msg.get(fd)
                    && !list.is_empty()
                {
                    let mut elems = Vec::new();
                    list.for_each(&mut |v| {
                        if elems.len() < 3 {
                            elems.push(format_scalar(pool, kind, &v));
                        }
                    });
                    if list.len() > 3 {
                        elems.push(format!("... ({} total)", list.len()));
                    }
                    parts.push(format!("{}: [{}]", fd.name(), elems.join(", ")));
                }
            }
            FieldKind::Map { .. } => {
                if let ValueRef::Map(map) = msg.get(fd)
                    && !map.is_empty()
                {
                    parts.push(format!("{}: <map len={}>", fd.name(), map.len()));
                }
            }
        }
    }
    let text = parts.join(", ");
    if text.len() > 500 {
        let end = text.floor_char_boundary(500);
        format!("{}...", &text[..end])
    } else {
        text
    }
}

fn same_f64(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
}

fn same_f32(a: f32, b: f32) -> bool {
    (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
}

fn first_scalar_diff(
    pool: &DescriptorPool,
    kind: SingularKind,
    path: &str,
    py_val: ValueRef<'_>,
    rs_val: ValueRef<'_>,
) -> Option<String> {
    let equal = match (&py_val, &rs_val) {
        (ValueRef::Bool(a), ValueRef::Bool(b)) => a == b,
        (ValueRef::I32(a), ValueRef::I32(b)) => a == b,
        (ValueRef::I64(a), ValueRef::I64(b)) => a == b,
        (ValueRef::U32(a), ValueRef::U32(b)) => a == b,
        (ValueRef::U64(a), ValueRef::U64(b)) => a == b,
        (ValueRef::F32(a), ValueRef::F32(b)) => same_f32(*a, *b),
        (ValueRef::F64(a), ValueRef::F64(b)) => same_f64(*a, *b),
        (ValueRef::String(a), ValueRef::String(b)) => a == b,
        (ValueRef::Bytes(a), ValueRef::Bytes(b)) => {
            if a == b {
                return None;
            }
            // Past the preview's length, both previews could be the same:
            // show the window around the first changed byte instead.
            if a.len() > 64 || b.len() > 64 {
                return Some(format!("{path}: {}", byte_window(a, b)));
            }
            false
        }
        (ValueRef::EnumNumber(a), ValueRef::EnumNumber(b)) => a == b,
        _ => false,
    };
    if equal {
        None
    } else {
        Some(format!(
            "{path}: python={} != rust={}",
            format_scalar(pool, kind, &py_val),
            format_scalar(pool, kind, &rs_val)
        ))
    }
}

fn collect_list(val: ValueRef<'_>) -> Vec<Value> {
    let mut items = Vec::new();
    if let ValueRef::List(list) = val {
        items.reserve(list.len());
        list.for_each(&mut |v| items.push(v.to_owned()));
    }
    items
}

fn collect_map(val: ValueRef<'_>) -> BTreeMap<MapKey, Value> {
    let mut entries = BTreeMap::new();
    if let ValueRef::Map(map) = val {
        map.for_each(&mut |k, v| {
            entries.insert(k.to_owned(), v.to_owned());
        });
    }
    entries
}

/// Returns a description of the first differing field path and both values,
/// walking fields in ascending field-number order, or `None` if decoded
/// messages are equal.
fn first_difference(
    pool: &DescriptorPool,
    py_msg: &DynamicMessage,
    rs_msg: &DynamicMessage,
    prefix: &str,
) -> Option<String> {
    let md = py_msg.message_descriptor();
    let mut fields: Vec<&FieldDescriptor> = md.fields().iter().collect();
    fields.sort_by_key(|f| f.number());

    for fd in fields {
        let path = if prefix.is_empty() {
            fd.name().to_owned()
        } else {
            format!("{prefix}.{}", fd.name())
        };
        match fd.kind() {
            FieldKind::Map {
                value: val_kind, ..
            } => {
                let py_map = collect_map(py_msg.get(fd));
                let rs_map = collect_map(rs_msg.get(fd));
                let py_keys: Vec<&MapKey> = py_map.keys().collect();
                let rs_keys: Vec<&MapKey> = rs_map.keys().collect();
                if py_keys != rs_keys {
                    let py_fmt: Vec<String> = py_keys.iter().map(|k| format_map_key(k)).collect();
                    let rs_fmt: Vec<String> = rs_keys.iter().map(|k| format_map_key(k)).collect();
                    return Some(format!(
                        "{path} (keys): python=[{}] != rust=[{}]",
                        py_fmt.join(", "),
                        rs_fmt.join(", ")
                    ));
                }
                for key in py_keys {
                    let entry_path = format!("{path}[{}]", format_map_key(key));
                    let py_val = &py_map[key];
                    let rs_val = &rs_map[key];
                    match (val_kind, py_val, rs_val) {
                        (
                            SingularKind::Message(_),
                            Value::Message(py_sub),
                            Value::Message(rs_sub),
                        ) => {
                            if let Some(diff) = first_difference(pool, py_sub, rs_sub, &entry_path)
                            {
                                return Some(diff);
                            }
                        }
                        _ => {
                            if let Some(diff) = first_scalar_diff(
                                pool,
                                val_kind,
                                &entry_path,
                                py_val.as_ref(),
                                rs_val.as_ref(),
                            ) {
                                return Some(diff);
                            }
                        }
                    }
                }
            }
            FieldKind::List(elem_kind) => {
                let py_list = collect_list(py_msg.get(fd));
                let rs_list = collect_list(rs_msg.get(fd));
                if py_list.len() != rs_list.len() {
                    let py_head: Vec<String> = py_list
                        .iter()
                        .take(3)
                        .map(|v| format_scalar(pool, elem_kind, &v.as_ref()))
                        .collect();
                    let rs_head: Vec<String> = rs_list
                        .iter()
                        .take(3)
                        .map(|v| format_scalar(pool, elem_kind, &v.as_ref()))
                        .collect();
                    return Some(format!(
                        "{path} (len): python={} != rust={}\n  python=[{}]\n  rust=[{}]",
                        py_list.len(),
                        rs_list.len(),
                        py_head.join(", "),
                        rs_head.join(", ")
                    ));
                }
                for (idx, (py_item, rs_item)) in py_list.iter().zip(&rs_list).enumerate() {
                    let item_path = format!("{path}[{idx}]");
                    match (elem_kind, py_item, rs_item) {
                        (
                            SingularKind::Message(_),
                            Value::Message(py_sub),
                            Value::Message(rs_sub),
                        ) => {
                            if let Some(diff) = first_difference(pool, py_sub, rs_sub, &item_path) {
                                return Some(diff);
                            }
                        }
                        _ => {
                            if let Some(diff) = first_scalar_diff(
                                pool,
                                elem_kind,
                                &item_path,
                                py_item.as_ref(),
                                rs_item.as_ref(),
                            ) {
                                return Some(diff);
                            }
                        }
                    }
                }
            }
            FieldKind::Singular(SingularKind::Message(_)) => {
                let py_has = py_msg.has(fd);
                let rs_has = rs_msg.has(fd);
                if py_has != rs_has {
                    let py_repr = if py_has {
                        match py_msg.get(fd) {
                            ValueRef::Message(sub) => {
                                format!("{{{}}}", format_message(pool, &sub.to_dynamic()))
                            }
                            _ => "<set>".to_owned(),
                        }
                    } else {
                        "<unset>".to_owned()
                    };
                    let rs_repr = if rs_has {
                        match rs_msg.get(fd) {
                            ValueRef::Message(sub) => {
                                format!("{{{}}}", format_message(pool, &sub.to_dynamic()))
                            }
                            _ => "<set>".to_owned(),
                        }
                    } else {
                        "<unset>".to_owned()
                    };
                    return Some(format!(
                        "{path} (presence): python={py_repr} != rust={rs_repr}"
                    ));
                }
                if py_has
                    && let (ValueRef::Message(py_sub), ValueRef::Message(rs_sub)) =
                        (py_msg.get(fd), rs_msg.get(fd))
                {
                    let py_dyn = py_sub.to_dynamic();
                    let rs_dyn = rs_sub.to_dynamic();
                    if let Some(diff) = first_difference(pool, &py_dyn, &rs_dyn, &path) {
                        return Some(diff);
                    }
                }
            }
            FieldKind::Singular(kind) => {
                if fd.presence() != FieldPresence::Implicit {
                    let py_has = py_msg.has(fd);
                    let rs_has = rs_msg.has(fd);
                    if py_has != rs_has {
                        let py_repr = if py_has {
                            format_scalar(pool, kind, &py_msg.get(fd))
                        } else {
                            "<unset>".to_owned()
                        };
                        let rs_repr = if rs_has {
                            format_scalar(pool, kind, &rs_msg.get(fd))
                        } else {
                            "<unset>".to_owned()
                        };
                        return Some(format!(
                            "{path} (presence): python={py_repr} != rust={rs_repr}"
                        ));
                    }
                    if !py_has {
                        continue;
                    }
                }
                if let Some(diff) =
                    first_scalar_diff(pool, kind, &path, py_msg.get(fd), rs_msg.get(fd))
                {
                    return Some(diff);
                }
            }
        }
    }
    None
}

/// Where two byte strings first differ, with a window of each around it.
fn byte_window(py_bytes: &[u8], rs_bytes: &[u8]) -> String {
    let limit = py_bytes.len().min(rs_bytes.len());
    let offset = py_bytes[..limit]
        .iter()
        .zip(&rs_bytes[..limit])
        .position(|(a, b)| a != b)
        .unwrap_or(limit);
    let start = offset.saturating_sub(16);
    let py_end = (offset + 32).min(py_bytes.len());
    let rs_end = (offset + 32).min(rs_bytes.len());
    format!(
        "bytes differ at offset {offset} \
         (python len={}, rust len={}):\n  python[{start}:{py_end}]: {}\n  rust  [{start}:{rs_end}]: {}",
        py_bytes.len(),
        rs_bytes.len(),
        hex(&py_bytes[start..py_end]),
        hex(&rs_bytes[start..rs_end]),
    )
}

fn compare_bytes(pool_label: &str, py_bytes: &[u8], rs_bytes: &[u8]) -> Result<(), String> {
    if py_bytes == rs_bytes {
        return Ok(());
    }
    let pool = Arc::clone(&POOL);
    let index = pool
        .message_index("ledare.dut.BlockUnderTest")
        .expect("dut.proto descriptors hold ledare.dut.BlockUnderTest");
    let py_msg = DynamicMessage::decode_with_options(
        Arc::clone(&pool),
        index,
        py_bytes,
        &build_decode::options(),
    )
    .map_err(|e| {
        format!(
            "{pool_label}: BlockUnderTest mismatch (failed to decode python bytes: {e}):\n{}",
            byte_window(py_bytes, rs_bytes)
        )
    })?;
    let rs_msg = DynamicMessage::decode_with_options(
        Arc::clone(&pool),
        index,
        rs_bytes,
        &build_decode::options(),
    )
    .map_err(|e| {
        format!(
            "{pool_label}: BlockUnderTest mismatch (failed to decode rust bytes: {e}):\n{}",
            byte_window(py_bytes, rs_bytes)
        )
    })?;
    let diff = first_difference(&pool, &py_msg, &rs_msg, "").unwrap_or_else(|| {
        format!(
            "decoded messages match, but wire {}",
            byte_window(py_bytes, rs_bytes)
        )
    });
    Err(format!("{pool_label}: BlockUnderTest mismatch:\n{diff}"))
}

fn run() -> Result<(), String> {
    let pool = env::var("PARITY_POOL").map_err(|_| "PARITY_POOL is not set".to_owned())?;
    let py_rloc = env::var("PARITY_PYTHON").map_err(|_| "PARITY_PYTHON is not set".to_owned())?;
    let rs_rloc = env::var("PARITY_RUST").map_err(|_| "PARITY_RUST is not set".to_owned())?;
    let rf = runfiles::Runfiles::create().map_err(|e| format!("runfiles: {e}"))?;
    let py_path: PathBuf = rf
        .rlocation(&py_rloc)
        .ok_or_else(|| format!("could not resolve PARITY_PYTHON runfile {py_rloc:?}"))?;
    let rs_path: PathBuf = rf
        .rlocation(&rs_rloc)
        .ok_or_else(|| format!("could not resolve PARITY_RUST runfile {rs_rloc:?}"))?;
    let py_bytes =
        std::fs::read(&py_path).map_err(|e| format!("read {}: {e}", py_path.display()))?;
    let rs_bytes =
        std::fs::read(&rs_path).map_err(|e| format!("read {}: {e}", rs_path.display()))?;
    compare_bytes(&pool, &py_bytes, &rs_bytes)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
