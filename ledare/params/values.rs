// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Language-neutral inline parameter value AST, exact RFC 8259 JSON parser,
//! and strict `with_values` merge.
//!
//! Enforces every rule of `parameters.py:_check_values` and
//! `quantity.py:check_values`, plus range/oneof/map-key checks matching
//! `json_format.ParseDict`, from both CLI `--values` JSON and Python objects
//! (via PyO3).

use std::collections::HashMap;
use std::sync::Arc;

use buffa_descriptor::reflect::{
    DynamicMessage, MapKey, MapValue, ReflectMessage as _, ReflectMessageMut as _, Value, ValueRef,
};
use buffa_descriptor::{FieldKind, MessageIndex, ScalarType, SingularKind};

use crate::ParamError;
use crate::schema::Schema;
use crate::validate::{field_dimension, is_quantity_message};

const MAX_JSON_DEPTH: usize = 128;

/// A map key in an inline parameter dict.
#[derive(Clone, Debug, PartialEq)]
pub enum ParamKey {
    /// A string key (exact field name or string map key).
    Str(String),
    /// An integer key that fits in `i128`.
    Int(i128),
    /// An integer key outside `i128`, preserved as its decimal string.
    BigInt(String),
    /// A floating-point key (from Python dicts).
    Float(f64),
    /// A boolean key.
    Bool(bool),
    /// Any other key (e.g. from Python), stored as its Python `repr`.
    Other(String),
}

impl ParamKey {
    /// Python `repr`-style formatting for error messages.
    #[must_use]
    pub fn python_repr(&self) -> String {
        match self {
            Self::Str(s) => python_format::repr(s),
            Self::Int(n) => n.to_string(),
            Self::BigInt(s) => s.clone(),
            Self::Float(f) => python_format::float_repr(*f),
            Self::Bool(b) => if *b { "True" } else { "False" }.to_owned(),
            Self::Other(r) => r.clone(),
        }
    }

    /// Python `str`-style formatting for a field path segment.
    #[must_use]
    pub fn display_segment(&self) -> String {
        match self {
            Self::Str(s) => s.clone(),
            Self::Int(n) => n.to_string(),
            Self::BigInt(s) => s.clone(),
            Self::Float(f) => python_format::float_repr(*f),
            Self::Bool(b) => if *b { "True" } else { "False" }.to_owned(),
            Self::Other(r) => r.clone(),
        }
    }
}

/// A language-neutral inline parameter value, constructed from either RFC 8259
/// JSON (`from_json_str`) or a Python object.
#[derive(Clone, Debug, PartialEq)]
pub enum ParamValue {
    /// JSON `null` / Python `None`.
    Null,
    /// Boolean value (`true`/`false`, `True`/`False`).
    Bool(bool),
    /// Signed integer within `i128`.
    Int(i128),
    /// Arbitrary-precision integer outside `i128`, preserved as decimal text.
    BigInt(String),
    /// Floating-point number (`f64`).
    Float(f64),
    /// UTF-8 string.
    Str(String),
    /// JSON array / Python `list`.
    List(Vec<ParamValue>),
    /// JSON object / Python `Mapping`.
    Map(Vec<(ParamKey, ParamValue)>),
    /// Unsupported Python object (e.g., `tuple`, `bytes`, custom object),
    /// carrying its Python `repr`.
    Other(String),
}

impl ParamValue {
    /// Parses an RFC 8259 JSON document directly into a [`ParamValue`].
    ///
    /// Uses Rust's exact IEEE 754 `str::parse::<f64>()` for floating-point
    /// tokens (containing `.`, `e`, or `E`) so round-trip floats never suffer
    /// 1-ULP rounding drift, and preserves integer tokens (without `.`/`e`/`E`)
    /// exactly as `Int(i128)` or `BigInt(raw_token)` for arbitrarily large
    /// integers.
    pub fn from_json_str(input: &str) -> Result<Self, ParamError> {
        let mut parser = JsonParser::new(input);
        let value = parser.parse_value(0)?;
        parser.skip_ws();
        if !parser.is_eof() {
            return Err(parser.err("trailing characters after JSON value"));
        }
        Ok(value)
    }

    /// Python `repr`-style formatting for error messages.
    #[must_use]
    pub fn python_repr(&self) -> String {
        match self {
            Self::Null => "None".to_owned(),
            Self::Bool(b) => if *b { "True" } else { "False" }.to_owned(),
            Self::Int(n) => n.to_string(),
            Self::BigInt(s) => s.clone(),
            Self::Float(f) => python_format::float_repr(*f),
            Self::Str(s) => python_format::repr(s),
            Self::List(items) => {
                let inner: Vec<String> = items.iter().map(Self::python_repr).collect();
                format!("[{}]", inner.join(", "))
            }
            Self::Map(entries) => {
                let inner: Vec<String> = entries
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k.python_repr(), v.python_repr()))
                    .collect();
                format!("{{{}}}", inner.join(", "))
            }
            Self::Other(r) => r.clone(),
        }
    }
}

struct JsonParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn err(&self, msg: &str) -> ParamError {
        ParamError::new(format!("{msg} at byte {}", self.pos))
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            match b {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn expect_bytes(&mut self, lit: &[u8]) -> Result<(), ParamError> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(self.err("unexpected token"))
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<ParamValue, ParamError> {
        if depth > MAX_JSON_DEPTH {
            return Err(self.err("JSON nested too deeply"));
        }
        self.skip_ws();
        let Some(b) = self.peek() else {
            return Err(self.err("unexpected end of JSON input"));
        };
        match b {
            b'n' => {
                self.expect_bytes(b"null")?;
                Ok(ParamValue::Null)
            }
            b't' => {
                self.expect_bytes(b"true")?;
                Ok(ParamValue::Bool(true))
            }
            b'f' => {
                self.expect_bytes(b"false")?;
                Ok(ParamValue::Bool(false))
            }
            b'"' => Ok(ParamValue::Str(self.parse_string()?)),
            b'[' => self.parse_array(depth + 1),
            b'{' => self.parse_object(depth + 1),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err(self.err("unexpected character")),
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<ParamValue, ParamError> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(ParamValue::List(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(ParamValue::List(items));
                }
                _ => return Err(self.err("expected ',' or ']' in array")),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<ParamValue, ParamError> {
        self.pos += 1; // '{'
        let mut entries: Vec<(ParamKey, ParamValue)> = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(ParamValue::Map(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(self.err("expected string key in object"));
            }
            let key = ParamKey::Str(self.parse_string()?);
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(self.err("expected ':' after object key"));
            }
            self.pos += 1;
            let val = self.parse_value(depth)?;
            // Match Python `json.loads` dict semantics: duplicate keys keep the
            // last value at the key's existing position.
            if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == &key) {
                *existing = val;
            } else {
                entries.push((key, val));
            }
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(ParamValue::Map(entries));
                }
                _ => return Err(self.err("expected ',' or '}' in object")),
            }
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, ParamError> {
        if self.pos + 4 > self.bytes.len() {
            return Err(self.err("truncated \\u escape"));
        }
        let chunk = &self.bytes[self.pos..self.pos + 4];
        if !chunk.iter().all(u8::is_ascii_hexdigit) {
            return Err(self.err("invalid hex digit in \\u escape"));
        }
        let hex = std::str::from_utf8(chunk).map_err(|_| self.err("invalid \\u escape"))?;
        let v = u16::from_str_radix(hex, 16).map_err(|_| self.err("invalid \\u escape"))?;
        self.pos += 4;
        Ok(v)
    }

    fn parse_string(&mut self) -> Result<String, ParamError> {
        self.pos += 1; // opening '"'
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let Some(esc) = self.peek() else {
                    return Err(self.err("unterminated escape sequence"));
                };
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code) {
                            if !self.bytes[self.pos..].starts_with(b"\\u") {
                                return Err(self.err("lone high surrogate in string"));
                            }
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err(self.err("invalid low surrogate in string"));
                            }
                            let cp = 0x1_0000
                                + ((u32::from(code) - 0xD800) << 10)
                                + (u32::from(low) - 0xDC00);
                            let ch = char::from_u32(cp)
                                .ok_or_else(|| self.err("invalid unicode scalar"))?;
                            out.push(ch);
                        } else if (0xDC00..=0xDFFF).contains(&code) {
                            return Err(self.err("lone low surrogate in string"));
                        } else {
                            let ch = char::from_u32(u32::from(code))
                                .ok_or_else(|| self.err("invalid unicode scalar"))?;
                            out.push(ch);
                        }
                    }
                    _ => return Err(self.err("invalid string escape")),
                }
                continue;
            }
            if b < 0x20 {
                return Err(self.err("unescaped control character in string"));
            }
            // Fast path: scan contiguous unescaped valid UTF-8 characters.
            let start = self.pos;
            while self.pos < self.bytes.len() {
                let c = self.bytes[self.pos];
                if c == b'"' || c == b'\\' || c < 0x20 {
                    break;
                }
                self.pos += 1;
            }
            out.push_str(&self.src[start..self.pos]);
        }
        Err(self.err("unterminated string"))
    }

    fn parse_number(&mut self) -> Result<ParamValue, ParamError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(self.err("leading zeros are not allowed in JSON numbers"));
                }
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(self.err("invalid JSON number")),
        }

        let mut is_float = false;
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            let frac_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == frac_start {
                return Err(self.err("expected digits after decimal point"));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let exp_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == exp_start {
                return Err(self.err("expected digits in exponent"));
            }
        }

        let token = &self.src[start..self.pos];
        if is_float {
            let f = token
                .parse::<f64>()
                .map_err(|_| self.err("invalid floating-point number"))?;
            Ok(ParamValue::Float(f))
        } else {
            match token.parse::<i128>() {
                Ok(n) => Ok(ParamValue::Int(n)),
                Err(_) => Ok(ParamValue::BigInt(token.to_owned())),
            }
        }
    }
}

/// Returns `base` with `values` strictly validated and merged over it, without
/// running `check_fields` on the result.
pub fn with_values(
    schema: &Schema,
    base: &DynamicMessage,
    values: &ParamValue,
    source: &str,
) -> Result<DynamicMessage, ParamError> {
    let msg_idx = base.message_index();
    check_values_tree(schema, values, msg_idx, "", source)?;
    check_quantity_values(schema, values, msg_idx, source)?;
    let mut merged = base.clone();
    apply_values_map(schema, &mut merged, values, "", source)?;
    Ok(merged)
}

fn lookup_exact_field<'a>(
    schema: &'a Schema,
    msg_idx: MessageIndex,
    key: &ParamKey,
) -> Option<&'a buffa_descriptor::FieldDescriptor> {
    let ParamKey::Str(name) = key else {
        return None;
    };
    let md = schema.pool().message(msg_idx);
    // `field_by_name` also matches camelCase JSON names; restrict to exact proto field name.
    md.field_by_name(name).filter(|fd| fd.name() == name)
}

fn check_values_tree(
    schema: &Schema,
    values: &ParamValue,
    msg_idx: MessageIndex,
    path: &str,
    source: &str,
) -> Result<(), ParamError> {
    let md = schema.pool().message(msg_idx);
    let ParamValue::Map(entries) = values else {
        let label = if path.is_empty() { "the values" } else { path };
        return Err(ParamError::new(format!(
            "{source}: {label}: a dict of {}'s fields, not {}",
            md.full_name(),
            values.python_repr()
        )));
    };
    for (key, value) in entries {
        let where_path = if path.is_empty() {
            key.display_segment()
        } else {
            format!("{path}.{}", key.display_segment())
        };
        let Some(fd) = lookup_exact_field(schema, msg_idx, key) else {
            let names: Vec<&str> = md.fields().iter().map(|f| f.name()).collect();
            return Err(ParamError::new(format!(
                "{source}: {where_path}: {} has no field {} (its fields: {})",
                md.full_name(),
                key.python_repr(),
                names.join(", ")
            )));
        };
        match fd.kind() {
            FieldKind::Map { value: vk, .. } => {
                let ParamValue::Map(map_entries) = value else {
                    return Err(ParamError::new(format!(
                        "{source}: {where_path}: a dict, not {}",
                        value.python_repr()
                    )));
                };
                for (item_key, item_val) in map_entries {
                    check_singular_value(
                        schema,
                        item_val,
                        vk,
                        &format!("{where_path}[{}]", item_key.python_repr()),
                        source,
                    )?;
                }
            }
            FieldKind::List(elem_kind) => {
                let ParamValue::List(items) = value else {
                    return Err(ParamError::new(format!(
                        "{source}: {where_path}: a list, not {}",
                        value.python_repr()
                    )));
                };
                for (index, item) in items.iter().enumerate() {
                    check_singular_value(
                        schema,
                        item,
                        elem_kind,
                        &format!("{where_path}[{index}]"),
                        source,
                    )?;
                }
            }
            FieldKind::Singular(sk) => {
                check_singular_value(schema, value, sk, &where_path, source)?;
            }
        }
    }
    Ok(())
}

fn check_singular_value(
    schema: &Schema,
    value: &ParamValue,
    kind: SingularKind,
    where_path: &str,
    source: &str,
) -> Result<(), ParamError> {
    let pool = schema.pool();
    match kind {
        SingularKind::Message(sub_idx) => {
            if schema
                .file_name_for_message(sub_idx)
                .starts_with("google/protobuf/")
            {
                return Err(ParamError::new(format!(
                    "{source}: {where_path}: a {}, which a dict doesn't set; state it in the file",
                    pool.message(sub_idx).full_name()
                )));
            }
            check_values_tree(schema, value, sub_idx, where_path, source)
        }
        SingularKind::Enum(enum_idx) => {
            let ed = pool.enumeration(enum_idx);
            let ok = matches!(value, ParamValue::Str(name) if ed.value_by_name(name).is_some());
            if !ok {
                let names: Vec<&str> = ed.values().iter().map(|v| v.name()).collect();
                return Err(ParamError::new(format!(
                    "{source}: {where_path}: one of {}, not {}",
                    names.join(", "),
                    value.python_repr()
                )));
            }
            Ok(())
        }
        SingularKind::Scalar(ScalarType::Bytes) => Err(ParamError::new(format!(
            "{source}: {where_path}: bytes, which a dict doesn't set; state them in the file"
        ))),
        SingularKind::Scalar(st) => {
            let (ok, expected) = match st {
                ScalarType::Int32
                | ScalarType::Sint32
                | ScalarType::Sfixed32
                | ScalarType::Int64
                | ScalarType::Sint64
                | ScalarType::Sfixed64
                | ScalarType::Uint32
                | ScalarType::Fixed32
                | ScalarType::Uint64
                | ScalarType::Fixed64 => (
                    matches!(value, ParamValue::Int(_) | ParamValue::BigInt(_)),
                    "an integer",
                ),
                ScalarType::Double | ScalarType::Float => (
                    matches!(
                        value,
                        ParamValue::Int(_) | ParamValue::BigInt(_) | ParamValue::Float(_)
                    ),
                    "a number",
                ),
                ScalarType::Bool => (matches!(value, ParamValue::Bool(_)), "True or False"),
                ScalarType::String => (matches!(value, ParamValue::Str(_)), "a string"),
                ScalarType::Bytes => unreachable!(),
            };
            if !ok {
                return Err(ParamError::new(format!(
                    "{source}: {where_path}: {expected}, not {}",
                    value.python_repr()
                )));
            }
            Ok(())
        }
    }
}

/// Validates every `ledare.Quantity` dict in `values`, matching
/// `quantity.py:check_values`.
fn check_quantity_values(
    schema: &Schema,
    values: &ParamValue,
    msg_idx: MessageIndex,
    source: &str,
) -> Result<(), ParamError> {
    let mut problems = Vec::new();
    collect_quantity_value_problems(schema, values, msg_idx, "", &mut problems)?;
    if !problems.is_empty() {
        return Err(ParamError::new(format!(
            "{source}: {}",
            problems.join("; ")
        )));
    }
    Ok(())
}

fn collect_quantity_value_problems(
    schema: &Schema,
    values: &ParamValue,
    msg_idx: MessageIndex,
    path: &str,
    out: &mut Vec<String>,
) -> Result<(), ParamError> {
    let md = schema.pool().message(msg_idx);
    let ParamValue::Map(entries) = values else {
        let label = if path.is_empty() { "the values" } else { path };
        out.push(format!(
            "{label}: a dict of {}'s fields, not {}",
            md.full_name(),
            values.python_repr()
        ));
        return Ok(());
    };
    for (key, value) in entries {
        let where_path = if path.is_empty() {
            key.display_segment()
        } else {
            format!("{path}.{}", key.display_segment())
        };
        let Some(fd) = lookup_exact_field(schema, msg_idx, key) else {
            out.push(format!(
                "{where_path}: {} has no field {}",
                md.full_name(),
                key.python_repr()
            ));
            continue;
        };
        let (target_idx, items): (MessageIndex, Vec<(String, &ParamValue)>) = match fd.kind() {
            FieldKind::Map {
                value: SingularKind::Message(val_idx),
                ..
            } => {
                let ParamValue::Map(map_entries) = value else {
                    out.push(format!("{where_path}: a dict, not {}", value.python_repr()));
                    continue;
                };
                let items = map_entries
                    .iter()
                    .map(|(k, v)| (format!("{where_path}[{}]", k.python_repr()), v))
                    .collect();
                (val_idx, items)
            }
            FieldKind::List(SingularKind::Message(elem_idx)) => {
                let ParamValue::List(list_items) = value else {
                    out.push(format!("{where_path}: a list, not {}", value.python_repr()));
                    continue;
                };
                let items = list_items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (format!("{where_path}[{i}]"), v))
                    .collect();
                (elem_idx, items)
            }
            FieldKind::Singular(SingularKind::Message(sub_idx)) => {
                (sub_idx, vec![(where_path.clone(), value)])
            }
            _ => continue,
        };

        if is_quantity_message(schema, target_idx) {
            let field_full_name = format!("{}.{}", md.full_name(), fd.name());
            let meta = schema.field_meta(msg_idx, fd.number());
            let dimension = field_dimension(&field_full_name, meta)?;
            for (at, item) in items {
                check_one_quantity_value(item, dimension, &at, out);
            }
        } else {
            for (at, item) in items {
                collect_quantity_value_problems(schema, item, target_idx, &at, out)?;
            }
        }
    }
    Ok(())
}

fn check_one_quantity_value(
    value: &ParamValue,
    dimension: &str,
    where_path: &str,
    out: &mut Vec<String>,
) {
    let ParamValue::Map(entries) = value else {
        out.push(format!(
            "{where_path}: a quantity is a dict of its value and its unit, not {}",
            value.python_repr()
        ));
        return;
    };
    let mut found_value: Option<&ParamValue> = None;
    let mut found_unit: Option<&ParamValue> = None;
    for (k, v) in entries {
        match k {
            ParamKey::Str(s) if s == "value" => found_value = Some(v),
            ParamKey::Str(s) if s == "unit" => found_unit = Some(v),
            _ => {
                out.push(format!(
                    "{where_path}: a quantity has no field {}, but value and unit",
                    k.python_repr()
                ));
            }
        }
    }
    let mut missing = Vec::new();
    if found_value.is_none() {
        missing.push("its value");
    }
    if found_unit.is_none() {
        missing.push("its unit");
    }
    if !missing.is_empty() {
        let without = missing.join(" and ");
        out.push(format!(
            "{where_path} is overridden without {without}: a quantity is set whole, \
             its value with its unit"
        ));
        return;
    }

    let number = found_value.expect("checked present");
    let unit_val = found_unit.expect("checked present");
    match number {
        ParamValue::Int(_) | ParamValue::Float(_) => {}
        ParamValue::BigInt(s) => {
            let as_f64 = s.parse::<f64>().unwrap_or(f64::INFINITY);
            if !as_f64.is_finite() {
                out.push(format!(
                    "{where_path}.value: a number that a double holds, not {s}"
                ));
            }
        }
        _ => {
            out.push(format!(
                "{where_path}.value: a number, not {}",
                number.python_repr()
            ));
        }
    }
    let ParamValue::Str(unit) = unit_val else {
        out.push(format!(
            "{where_path}.unit: a str, not {}",
            unit_val.python_repr()
        ));
        return;
    };
    if let Err(err) = quantity::of_dimension(unit, dimension) {
        out.push(format!("{where_path}: {err}"));
    }
}

fn apply_values_map(
    schema: &Schema,
    msg: &mut DynamicMessage,
    values: &ParamValue,
    path: &str,
    source: &str,
) -> Result<(), ParamError> {
    let ParamValue::Map(entries) = values else {
        return Err(ParamError::new(format!(
            "{source}: {}: expected a dict",
            if path.is_empty() { "the values" } else { path }
        )));
    };
    let pool = Arc::clone(schema.pool());
    let msg_idx = msg.message_index();
    let md = pool.message(msg_idx);
    let mut seen_oneofs: HashMap<u16, &str> = HashMap::new();

    for (key, val) in entries {
        let where_path = if path.is_empty() {
            key.display_segment()
        } else {
            format!("{path}.{}", key.display_segment())
        };
        let fd = lookup_exact_field(schema, msg_idx, key).ok_or_else(|| {
            ParamError::new(format!(
                "{source}: {where_path}: {} has no field {}",
                md.full_name(),
                key.python_repr()
            ))
        })?;

        if let Some(oi) = fd.oneof_index() {
            let oneof = &md.oneofs()[oi as usize];
            if !oneof.is_synthetic()
                && let Some(prev) = seen_oneofs.insert(oi, fd.name())
            {
                let loc = if path.is_empty() {
                    md.full_name().to_owned()
                } else {
                    path.to_owned()
                };
                return Err(ParamError::new(format!(
                    "{source}: Message type \"{}\" should not have multiple \"{}\" oneof \
                     fields set at {loc} (\"{prev}\" and \"{}\")",
                    md.full_name(),
                    oneof.name(),
                    fd.name()
                )));
            }
        }

        match fd.kind() {
            FieldKind::Singular(SingularKind::Message(sub_idx)) => {
                if is_quantity_message(schema, sub_idx) {
                    let mut fresh = DynamicMessage::new(Arc::clone(&pool), sub_idx);
                    apply_values_map(schema, &mut fresh, val, &where_path, source)?;
                    msg.try_set(fd, Value::Message(fresh))
                        .map_err(|e| ParamError::new(format!("{source}: {where_path}: {e}")))?;
                } else {
                    let mut sub = if msg.has(fd) {
                        match msg.get(fd) {
                            ValueRef::Message(existing) => existing.to_dynamic(),
                            _ => DynamicMessage::new(Arc::clone(&pool), sub_idx),
                        }
                    } else {
                        DynamicMessage::new(Arc::clone(&pool), sub_idx)
                    };
                    apply_values_map(schema, &mut sub, val, &where_path, source)?;
                    msg.try_set(fd, Value::Message(sub))
                        .map_err(|e| ParamError::new(format!("{source}: {where_path}: {e}")))?;
                }
            }
            FieldKind::Singular(sk) => {
                let converted = convert_singular(schema, val, sk, &where_path, source)?;
                msg.try_set(fd, converted)
                    .map_err(|e| ParamError::new(format!("{source}: {where_path}: {e}")))?;
            }
            FieldKind::List(elem_kind) => {
                let ParamValue::List(items) = val else {
                    return Err(ParamError::new(format!(
                        "{source}: {where_path}: a list, not {}",
                        val.python_repr()
                    )));
                };
                if items.is_empty() {
                    msg.clear(fd);
                } else {
                    let mut converted = Vec::with_capacity(items.len());
                    for (index, item) in items.iter().enumerate() {
                        let at = format!("{where_path}[{index}]");
                        let elem = match elem_kind {
                            SingularKind::Message(sub_idx) => {
                                let mut sub = DynamicMessage::new(Arc::clone(&pool), sub_idx);
                                apply_values_map(schema, &mut sub, item, &at, source)?;
                                Value::Message(sub)
                            }
                            other => convert_singular(schema, item, other, &at, source)?,
                        };
                        converted.push(elem);
                    }
                    msg.try_set(fd, Value::List(converted))
                        .map_err(|e| ParamError::new(format!("{source}: {where_path}: {e}")))?;
                }
            }
            FieldKind::Map {
                key: key_ty,
                value: val_kind,
            } => {
                let ParamValue::Map(map_entries) = val else {
                    return Err(ParamError::new(format!(
                        "{source}: {where_path}: a dict, not {}",
                        val.python_repr()
                    )));
                };
                if map_entries.is_empty() {
                    msg.clear(fd);
                } else {
                    let mut converted: Vec<(MapKey, Value)> = Vec::with_capacity(map_entries.len());
                    for (mk, mv) in map_entries {
                        let at = format!("{where_path}[{}]", mk.python_repr());
                        let proto_key = convert_map_key(mk, key_ty, &at, source)?;
                        match val_kind {
                            SingularKind::Message(sub_idx) => {
                                if is_quantity_message(schema, sub_idx) {
                                    let mut fresh = DynamicMessage::new(Arc::clone(&pool), sub_idx);
                                    apply_values_map(schema, &mut fresh, mv, &at, source)?;
                                    if let Some((_, existing)) =
                                        converted.iter_mut().find(|(k, _)| k == &proto_key)
                                    {
                                        *existing = Value::Message(fresh);
                                    } else {
                                        converted.push((proto_key, Value::Message(fresh)));
                                    }
                                } else if let Some((_, Value::Message(existing_sub))) =
                                    converted.iter_mut().find(|(k, _)| k == &proto_key)
                                {
                                    // Aliased keys (e.g. `"1"` and `"01"`) merge into the same
                                    // message entry, matching protobuf `json_format.ParseDict`.
                                    apply_values_map(schema, existing_sub, mv, &at, source)?;
                                } else {
                                    let mut sub = DynamicMessage::new(Arc::clone(&pool), sub_idx);
                                    apply_values_map(schema, &mut sub, mv, &at, source)?;
                                    converted.push((proto_key, Value::Message(sub)));
                                }
                            }
                            other => {
                                let proto_val = convert_singular(schema, mv, other, &at, source)?;
                                if let Some((_, existing)) =
                                    converted.iter_mut().find(|(k, _)| k == &proto_key)
                                {
                                    *existing = proto_val;
                                } else {
                                    converted.push((proto_key, proto_val));
                                }
                            }
                        }
                    }
                    msg.try_set(fd, Value::Map(MapValue::from_entries(converted)))
                        .map_err(|e| ParamError::new(format!("{source}: {where_path}: {e}")))?;
                }
            }
        }
    }
    Ok(())
}

fn convert_singular(
    schema: &Schema,
    value: &ParamValue,
    kind: SingularKind,
    where_path: &str,
    source: &str,
) -> Result<Value, ParamError> {
    match kind {
        SingularKind::Enum(enum_idx) => {
            let ParamValue::Str(name) = value else {
                return Err(ParamError::new(format!(
                    "{source}: {where_path}: invalid enum value {}",
                    value.python_repr()
                )));
            };
            let ev = schema
                .pool()
                .enumeration(enum_idx)
                .value_by_name(name)
                .ok_or_else(|| {
                    ParamError::new(format!(
                        "{source}: {where_path}: unknown enum value {}",
                        value.python_repr()
                    ))
                })?;
            Ok(Value::EnumNumber(ev.number()))
        }
        SingularKind::Scalar(st) => match st {
            ScalarType::Int32 | ScalarType::Sint32 | ScalarType::Sfixed32 => {
                let n = extract_int(value, "int32", where_path, source)?;
                let v = i32::try_from(n).map_err(|_| {
                    ParamError::new(format!(
                        "{source}: {where_path}: integer {n} is out of range for int32"
                    ))
                })?;
                Ok(Value::I32(v))
            }
            ScalarType::Int64 | ScalarType::Sint64 | ScalarType::Sfixed64 => {
                let n = extract_int(value, "int64", where_path, source)?;
                let v = i64::try_from(n).map_err(|_| {
                    ParamError::new(format!(
                        "{source}: {where_path}: integer {n} is out of range for int64"
                    ))
                })?;
                Ok(Value::I64(v))
            }
            ScalarType::Uint32 | ScalarType::Fixed32 => {
                let n = extract_int(value, "uint32", where_path, source)?;
                let v = u32::try_from(n).map_err(|_| {
                    ParamError::new(format!(
                        "{source}: {where_path}: integer {n} is out of range for uint32"
                    ))
                })?;
                Ok(Value::U32(v))
            }
            ScalarType::Uint64 | ScalarType::Fixed64 => {
                let n = extract_int(value, "uint64", where_path, source)?;
                let v = u64::try_from(n).map_err(|_| {
                    ParamError::new(format!(
                        "{source}: {where_path}: integer {n} is out of range for uint64"
                    ))
                })?;
                Ok(Value::U64(v))
            }
            ScalarType::Double => {
                let v = extract_finite_f64(value, "double", where_path, source)?;
                Ok(Value::F64(v))
            }
            ScalarType::Float => {
                let v = extract_finite_f64(value, "float", where_path, source)?;
                // Check against exact `f32::MAX`/`f32::MIN` BEFORE narrowing,
                // matching protobuf `json_format._ConvertFloat` (`_FLOAT_MAX`).
                if v > f64::from(f32::MAX) {
                    return Err(ParamError::new(format!(
                        "{source}: {where_path}: Float value too large ({})",
                        value.python_repr()
                    )));
                }
                if v < f64::from(f32::MIN) {
                    return Err(ParamError::new(format!(
                        "{source}: {where_path}: Float value too small ({})",
                        value.python_repr()
                    )));
                }
                Ok(Value::F32(v as f32))
            }
            ScalarType::Bool => match value {
                ParamValue::Bool(b) => Ok(Value::Bool(*b)),
                _ => Err(ParamError::new(format!(
                    "{source}: {where_path}: True or False, not {}",
                    value.python_repr()
                ))),
            },
            ScalarType::String => match value {
                ParamValue::Str(s) => Ok(Value::String(s.clone())),
                _ => Err(ParamError::new(format!(
                    "{source}: {where_path}: a string, not {}",
                    value.python_repr()
                ))),
            },
            ScalarType::Bytes => Err(ParamError::new(format!(
                "{source}: {where_path}: bytes, which a dict doesn't set; state them in the file"
            ))),
        },
        SingularKind::Message(_) => unreachable!("handled by caller"),
    }
}

fn extract_int(
    value: &ParamValue,
    type_name: &str,
    where_path: &str,
    source: &str,
) -> Result<i128, ParamError> {
    match value {
        ParamValue::Int(n) => Ok(*n),
        ParamValue::BigInt(s) => Err(ParamError::new(format!(
            "{source}: {where_path}: integer {s} is out of range for {type_name}"
        ))),
        _ => Err(ParamError::new(format!(
            "{source}: {where_path}: an integer, not {}",
            value.python_repr()
        ))),
    }
}

fn extract_finite_f64(
    value: &ParamValue,
    type_name: &str,
    where_path: &str,
    source: &str,
) -> Result<f64, ParamError> {
    match value {
        ParamValue::Int(n) => Ok(*n as f64),
        ParamValue::BigInt(s) => {
            let f = s.parse::<f64>().unwrap_or(f64::INFINITY);
            if !f.is_finite() {
                return Err(ParamError::new(format!(
                    "{source}: {where_path}: number {s} is out of range for {type_name}"
                )));
            }
            Ok(f)
        }
        ParamValue::Float(f) => {
            if !f.is_finite() {
                return Err(ParamError::new(format!(
                    "{source}: {where_path}: number {} is not a finite {type_name}",
                    python_format::float_repr(*f)
                )));
            }
            Ok(*f)
        }
        _ => Err(ParamError::new(format!(
            "{source}: {where_path}: a number, not {}",
            value.python_repr()
        ))),
    }
}

/// Zero code points of every Unicode 15.0.0 `Nd` (Decimal_Number) 10-digit
/// block (matching Python 3.12 `int()` / `float()` digit normalization).
const UNICODE_DECIMAL_ZEROS: [u32; 68] = [
    0x0030, 0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66, 0x0CE6,
    0x0D66, 0x0DE6, 0x0E50, 0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80,
    0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0,
    0xFF10, 0x104A0, 0x10D30, 0x11066, 0x110F0, 0x11136, 0x111D0, 0x112F0, 0x11450, 0x114D0,
    0x11650, 0x116C0, 0x11730, 0x118E0, 0x11950, 0x11C50, 0x11D50, 0x11DA0, 0x11F50, 0x16A60,
    0x16AC0, 0x16B50, 0x1D7CE, 0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6, 0x1E140, 0x1E2F0, 0x1E4F0,
    0x1E950, 0x1FBF0,
];

fn unicode_decimal_digit(ch: char) -> Option<u8> {
    if ch.is_ascii_digit() {
        return Some(ch as u8);
    }
    let cp = ch as u32;
    let idx = UNICODE_DECIMAL_ZEROS.partition_point(|&z| z <= cp);
    if idx == 0 {
        return None;
    }
    let delta = cp - UNICODE_DECIMAL_ZEROS[idx - 1];
    (delta < 10).then(|| b'0' + delta as u8)
}

/// Normalizes a Python `int()` / `float()` string: maps Unicode `Nd` decimal
/// digits to ASCII `'0'..='9'` and strips PEP 515 single underscores that
/// appear strictly between two digits.
fn normalize_python_numeric_str(s: &str) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut ascii = Vec::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if let Some(d) = unicode_decimal_digit(ch) {
            ascii.push(d);
        } else if ch.is_ascii() {
            ascii.push(ch as u8);
        } else {
            return None;
        }
    }
    let mut out = String::with_capacity(ascii.len());
    for (i, &b) in ascii.iter().enumerate() {
        if b == b'_' {
            let prev_digit = i > 0 && ascii[i - 1].is_ascii_digit();
            let next_digit = i + 1 < ascii.len() && ascii[i + 1].is_ascii_digit();
            if !(prev_digit && next_digit) {
                return None;
            }
            continue;
        }
        out.push(b as char);
    }
    Some(out)
}

/// Parses an integer map key matching protobuf `json_format._ConvertInteger`,
/// returning an `i128` for values that fit in `[-2^63, 2^64 - 1]`.
fn parse_int_map_key(key: &ParamKey) -> Option<i128> {
    match key {
        ParamKey::Int(n) => Some(*n),
        ParamKey::Float(f) => finite_integer_f64_to_i128(*f),
        ParamKey::Str(s) => {
            // `json_format._ConvertInteger` rejects any string containing an ASCII space.
            if s.contains(' ') {
                return None;
            }
            let normalized = normalize_python_numeric_str(s)?;
            if let Ok(n) = normalized.parse::<i128>() {
                return Some(n);
            }
            // Fallback to integer-valued float string (e.g. `"1e1"`, `"1.0_0e1"`).
            let f = normalized.parse::<f64>().ok()?;
            finite_integer_f64_to_i128(f)
        }
        ParamKey::BigInt(_) | ParamKey::Bool(_) | ParamKey::Other(_) => None,
    }
}

fn finite_integer_f64_to_i128(f: f64) -> Option<i128> {
    if !f.is_finite() || f.fract() != 0.0 {
        return None;
    }
    // Every proto integer map key lies in `[i64::MIN, u64::MAX]`, well within
    // `i128`; `2^63` and `2^64` are exact in IEEE 754 `f64`.
    const NEG_TWO_63: f64 = -9_223_372_036_854_775_808.0; // -2^63
    const TWO_64: f64 = 18_446_744_073_709_551_616.0; // 2^64
    if !(NEG_TWO_63..TWO_64).contains(&f) {
        return None;
    }
    Some(f as i128)
}

fn convert_map_key(
    key: &ParamKey,
    key_ty: ScalarType,
    where_path: &str,
    source: &str,
) -> Result<MapKey, ParamError> {
    match key_ty {
        ScalarType::String => match key {
            ParamKey::Str(s) => Ok(MapKey::String(s.clone())),
            _ => Err(ParamError::new(format!(
                "{source}: {where_path}: invalid string map key {}",
                key.python_repr()
            ))),
        },
        // `json_format._ConvertBool(key, require_str=True)` requires string
        // `"true"` or `"false"`, rejecting Python `True`/`False`.
        ScalarType::Bool => match key {
            ParamKey::Str(s) if s == "true" => Ok(MapKey::Bool(true)),
            ParamKey::Str(s) if s == "false" => Ok(MapKey::Bool(false)),
            _ => Err(ParamError::new(format!(
                "{source}: {where_path}: invalid bool map key {}",
                key.python_repr()
            ))),
        },
        ScalarType::Int32 | ScalarType::Sint32 | ScalarType::Sfixed32 => parse_int_map_key(key)
            .and_then(|n| i32::try_from(n).ok())
            .map(MapKey::I32)
            .ok_or_else(|| {
                ParamError::new(format!(
                    "{source}: {where_path}: invalid int32 map key {}",
                    key.python_repr()
                ))
            }),
        ScalarType::Int64 | ScalarType::Sint64 | ScalarType::Sfixed64 => parse_int_map_key(key)
            .and_then(|n| i64::try_from(n).ok())
            .map(MapKey::I64)
            .ok_or_else(|| {
                ParamError::new(format!(
                    "{source}: {where_path}: invalid int64 map key {}",
                    key.python_repr()
                ))
            }),
        ScalarType::Uint32 | ScalarType::Fixed32 => parse_int_map_key(key)
            .and_then(|n| u32::try_from(n).ok())
            .map(MapKey::U32)
            .ok_or_else(|| {
                ParamError::new(format!(
                    "{source}: {where_path}: invalid uint32 map key {}",
                    key.python_repr()
                ))
            }),
        ScalarType::Uint64 | ScalarType::Fixed64 => parse_int_map_key(key)
            .and_then(|n| u64::try_from(n).ok())
            .map(MapKey::U64)
            .ok_or_else(|| {
                ParamError::new(format!(
                    "{source}: {where_path}: invalid uint64 map key {}",
                    key.python_repr()
                ))
            }),
        _ => Err(ParamError::new(format!(
            "{source}: {where_path}: unsupported map key type"
        ))),
    }
}
