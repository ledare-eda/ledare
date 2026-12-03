// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A message in protobuf's text format as Python's protobuf writes it,
//! `text_format.MessageToString` of the pinned protobuf with its defaults
//! (6.33.4, `as_utf8`), so that the reports that the runner writes through
//! the crate are the bytes that it wrote with Python's (proposals/
//! measurements.md, step 3, the seventh slice): each field that the message
//! holds, as Python's `ListFields` lists them, in the order of their
//! numbers, a repeated field's elements in their order, and a map's entries
//! in the order of their keys; a double as Python's `repr` writes it, a
//! float as the shortest of Python's "g" that reads back as it, a string
//! escaped as Python's `CEscape` escapes it, a bytes' every byte, an enum
//! by its value's name, else its number, and a message within braces,
//! indented by two spaces a level. Unknown fields are left out, as Python
//! leaves them; a group-like field is named by its type, and an extension
//! by its full name in brackets, as Python names them. A `google.protobuf.
//! Any` is written as a message of its fields, where Python writes the
//! message that it packs if its pool holds the type, and a message set's
//! extension by its field's name, where Python names it by its type: no
//! message of Ledare's is either. `text_format_python_test` holds it to
//! Python's on random messages of every kind of field, and each spec
//! check's `<check>_report_text_test` every report that the runner wrote.

use std::fmt::Write as _;
use std::sync::{Arc, LazyLock};

use buffa::editions::FieldPresence;
use buffa::{DecodeError, DecodeOptions, Message};
use buffa_descriptor::generated::descriptor::DescriptorProto;
use buffa_descriptor::{
    DescriptorPool, DynamicMessage, FieldDescriptor, FieldKind, MapKey, MessageDescriptor,
    ReflectMessage, SingularKind, Value, ValueRef,
};
use spec_report_rust_proto::ledare::SpecReport;

/// The descriptors of spec_report.proto and of the files that it imports,
/// which the build writes (BUILD.bazel's `spec_report_descriptors`).
static DESCRIPTORS: &[u8] = include_bytes!(env!("SPEC_REPORT_DESCRIPTORS"));

static POOL: LazyLock<Arc<DescriptorPool>> = LazyLock::new(|| {
    Arc::new(DescriptorPool::decode(DESCRIPTORS).expect("spec_report.proto's descriptors decode"))
});

/// `report`, `ledare.SpecReport`'s bytes, in the text format, as Python's
/// protobuf writes it: a report that the runner writes. Its bytes are read
/// as `reports::decoded` reads them, without buffa's default budget of the
/// memory that repeated fields expand into.
pub fn report(bytes: &[u8]) -> Result<String, DecodeError> {
    let pool = Arc::clone(&POOL);
    let index = pool
        .message_index("ledare.SpecReport")
        .expect("spec_report.proto's descriptors hold ledare.SpecReport");
    let options = DecodeOptions::new().with_element_memory_limit(usize::MAX);
    let message = DynamicMessage::decode_with_options(pool, index, bytes, &options)?;
    Ok(text(&message))
}

/// `report` in the text format, as Python's protobuf writes it.
pub fn spec_report(report: &SpecReport) -> String {
    self::report(&report.encode_to_vec()).expect("a report's own bytes decode")
}

/// `message` in the text format, as Python's protobuf writes it.
pub fn text(message: &dyn ReflectMessage) -> String {
    let mut writer = Writer {
        pool: message.pool(),
        out: String::new(),
    };
    writer.message(message, 0);
    writer.out
}

struct Writer<'a> {
    pool: &'a DescriptorPool,
    out: String,
}

impl Writer<'_> {
    /// Each field that `message` holds, in the order of their numbers, as
    /// Python's `ListFields` lists them: a field of explicit presence that
    /// it holds, one of implicit presence that isn't its default, -0.0
    /// isn't, and a repeated field or a map that isn't empty.
    fn message(&mut self, message: &dyn ReflectMessage, indent: usize) {
        let containing = message.message_descriptor();
        message.for_each_set(&mut |field, value| self.field(containing, field, value, indent));
    }

    fn field(
        &mut self,
        containing: &MessageDescriptor,
        field: &FieldDescriptor,
        value: ValueRef<'_>,
        indent: usize,
    ) {
        let name = self.name(containing, field);
        match (field.kind(), value) {
            (FieldKind::Singular(kind), value) => self.element(&name, kind, value, indent),
            (FieldKind::List(kind), ValueRef::List(list)) => {
                list.for_each(&mut |element| self.element(&name, kind, element, indent));
            }
            (
                FieldKind::Map {
                    key: key_type,
                    value: kind,
                },
                ValueRef::Map(map),
            ) => {
                let (key_kept, value_kept) = self.entry_presence(containing, field);
                let mut entries = Vec::with_capacity(map.len());
                map.for_each(&mut |key, value| entries.push((key.to_owned(), value.to_owned())));
                // Python's `sorted` of the keys: of strs, by their code
                // points, which is the order of their UTF-8 bytes.
                entries.sort_by(|(a, _), (b, _)| a.cmp(b));
                // Each entry as Python writes the entry message that it
                // makes of it: its key and its value, each where the entry
                // holds it, a message's always.
                for (key, value) in &entries {
                    self.open(&name, indent);
                    let key = map_key(key);
                    if key_kept || !is_default(&key) {
                        let kind = SingularKind::Scalar(key_type);
                        self.element("key", kind, key.as_ref(), indent + 2);
                    }
                    if value_kept || matches!(kind, SingularKind::Message(_)) || !is_default(value)
                    {
                        self.element("value", kind, value.as_ref(), indent + 2);
                    }
                    self.close(indent);
                }
            }
            (kind, value) => unreachable!("a field of {kind:?} holds {value:?}"),
        }
    }

    /// A field's name as Python writes it: an extension's full name in
    /// brackets, a group-like field's type's name, or the field's own.
    fn name(&self, containing: &MessageDescriptor, field: &FieldDescriptor) -> String {
        if containing.field(field.number()).is_none() {
            let extension = self
                .pool
                .message_index(containing.full_name())
                .and_then(|index| self.pool.extension_for(index, field.number()))
                .expect("a field that its message doesn't declare is an extension of it");
            return format!("[{}]", extension.full_name());
        }
        if let FieldKind::Singular(SingularKind::Message(index))
        | FieldKind::List(SingularKind::Message(index)) = field.kind()
        {
            // Python's `_IsGroupLike`: delimited, of a type declared in
            // the field's own message, and named as its type, lowercased.
            let type_name = self.pool.message(index).full_name();
            let scope = format!("{}.", containing.full_name());
            if let Some(simple) = type_name.strip_prefix(&scope)
                && field.is_delimited()
                && !simple.contains('.')
                && field.name() == simple.to_lowercase()
            {
                return simple.to_owned();
            }
        }
        field.name().to_owned()
    }

    /// Whether a map's entries hold their key and their value where they
    /// are their defaults, as Python's `ListFields` lists the fields of the
    /// entry that it makes of them: where they are of explicit presence, as
    /// in an edition's file, and not in proto3's.
    fn entry_presence(
        &self,
        containing: &MessageDescriptor,
        field: &FieldDescriptor,
    ) -> (bool, bool) {
        let entry = self
            .entry_type(containing, field.number())
            .expect("a map's entry is declared in its message");
        let explicit = |number: u32| {
            entry
                .field(number)
                .is_some_and(|field| field.presence() != FieldPresence::Implicit)
        };
        (explicit(1), explicit(2))
    }

    /// The entry message of the map field `number` of `containing`: the
    /// type that its declaration names.
    fn entry_type(
        &self,
        containing: &MessageDescriptor,
        number: u32,
    ) -> Option<&MessageDescriptor> {
        let file = self.pool.file_containing_symbol(containing.full_name())?;
        let package = file.package.as_deref().unwrap_or_default();
        let local = match package {
            "" => containing.full_name(),
            package => containing
                .full_name()
                .strip_prefix(package)?
                .strip_prefix('.')?,
        };
        let mut parts = local.split('.');
        let first = parts.next()?;
        let mut declared: &DescriptorProto = file
            .message_type
            .iter()
            .find(|message| message.name.as_deref() == Some(first))?;
        for part in parts {
            declared = declared
                .nested_type
                .iter()
                .find(|message| message.name.as_deref() == Some(part))?;
        }
        let type_name = declared
            .field
            .iter()
            .find(|field| field.number.and_then(|n| u32::try_from(n).ok()) == Some(number))?
            .type_name
            .as_deref()?;
        self.pool
            .message_by_name(type_name.strip_prefix('.').unwrap_or(type_name))
    }

    /// A field's one value, or one element of a repeated field: `name:
    /// value`, or a message's fields within braces.
    fn element(&mut self, name: &str, kind: SingularKind, value: ValueRef<'_>, indent: usize) {
        match (kind, value) {
            (SingularKind::Message(_), ValueRef::Message(message)) => {
                self.open(name, indent);
                self.message(&*message, indent + 2);
                self.close(indent);
            }
            (kind, value) => {
                let written = self.scalar(kind, value);
                let _ = writeln!(self.out, "{:indent$}{name}: {written}", "");
            }
        }
    }

    fn open(&mut self, name: &str, indent: usize) {
        let _ = writeln!(self.out, "{:indent$}{name} {{", "");
    }

    fn close(&mut self, indent: usize) {
        let _ = writeln!(self.out, "{:indent$}}}", "");
    }

    /// A value that isn't a message, as Python's `PrintFieldValue` writes
    /// it.
    fn scalar(&self, kind: SingularKind, value: ValueRef<'_>) -> String {
        match value {
            ValueRef::Bool(value) => String::from(if value { "true" } else { "false" }),
            ValueRef::I32(value) => value.to_string(),
            ValueRef::I64(value) => value.to_string(),
            ValueRef::U32(value) => value.to_string(),
            ValueRef::U64(value) => value.to_string(),
            ValueRef::F64(value) => ledare_literals::float(value),
            ValueRef::F32(value) => float(value),
            ValueRef::String(value) => format!("\"{}\"", escaped_str(value)),
            ValueRef::Bytes(value) => format!("\"{}\"", escaped_bytes(value)),
            ValueRef::EnumNumber(number) => match kind {
                SingularKind::Enum(index) => match self.pool.enumeration(index).value(number) {
                    Some(value) => value.name().to_owned(),
                    None => number.to_string(),
                },
                kind => unreachable!("an enum's number in a field of {kind:?}"),
            },
            value @ (ValueRef::Message(_) | ValueRef::List(_) | ValueRef::Map(_)) => {
                unreachable!("{value:?} isn't a scalar")
            }
        }
    }
}

/// A float as Python writes it: "nan", or the `repr` of
/// `type_checkers.ToShortestFloat`, the first of its "g" from six
/// significant digits that reads back as the same float.
fn float(value: f32) -> String {
    if value.is_nan() {
        return "nan".to_owned();
    }
    let shortest = (6..)
        .map(|precision| {
            python_format::format_general(f64::from(value), precision)
                .parse::<f64>()
                .expect("Python's \"g\" of a float reads as a double")
        })
        .find(|rounded| *rounded as f32 == value)
        .expect("nine significant digits read back as any float");
    ledare_literals::float(shortest)
}

/// `text` as Python's protobuf's `CEscape` escapes a str, keeping what
/// isn't ASCII (`as_utf8`): a tab, a newline and a carriage return as C
/// writes them, a double quote, a single quote and a backslash after a
/// backslash, and ASCII's other controls in three octal digits.
fn escaped_str(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for c in text.chars() {
        match u8::try_from(c) {
            Ok(byte) if byte.is_ascii() => escape_ascii(byte, &mut written),
            _ => written.push(c),
        }
    }
    written
}

/// `bytes` as Python's protobuf's `CEscape` escapes a bytes field: its
/// printable ASCII as text, escaped as a str's, and every other byte in
/// three octal digits.
fn escaped_bytes(bytes: &[u8]) -> String {
    let mut written = String::with_capacity(bytes.len());
    for &byte in bytes {
        escape_ascii(byte, &mut written);
    }
    written
}

/// One byte as `CEscape` writes it: as a str's ASCII, and above it in three
/// octal digits.
fn escape_ascii(byte: u8, written: &mut String) {
    match byte {
        b'\t' => written.push_str("\\t"),
        b'\n' => written.push_str("\\n"),
        b'\r' => written.push_str("\\r"),
        b'"' => written.push_str("\\\""),
        b'\'' => written.push_str("\\'"),
        b'\\' => written.push_str("\\\\"),
        b' '..=b'~' => written.push(char::from(byte)),
        _ => {
            let _ = write!(written, "\\{byte:03o}");
        }
    }
}

/// A map's key as the value of the entry's field `key`.
fn map_key(key: &MapKey) -> Value {
    match key {
        MapKey::Bool(key) => Value::Bool(*key),
        MapKey::I32(key) => Value::I32(*key),
        MapKey::I64(key) => Value::I64(*key),
        MapKey::U32(key) => Value::U32(*key),
        MapKey::U64(key) => Value::U64(*key),
        MapKey::String(key) => Value::String(key.clone()),
    }
}

/// Whether `value` is its type's default, which a field of implicit
/// presence doesn't hold: false, 0, +0.0 but not -0.0, an empty string or
/// bytes, and an enum's 0.
fn is_default(value: &Value) -> bool {
    match value {
        Value::Bool(value) => !value,
        Value::I32(value) => *value == 0,
        Value::I64(value) => *value == 0,
        Value::U32(value) => *value == 0,
        Value::U64(value) => *value == 0,
        Value::F32(value) => value.to_bits() == 0,
        Value::F64(value) => value.to_bits() == 0,
        Value::String(value) => value.is_empty(),
        Value::Bytes(value) => value.is_empty(),
        Value::EnumNumber(value) => *value == 0,
        Value::Message(_) | Value::List(_) | Value::Map(_) => false,
    }
}

#[cfg(test)]
#[path = "text_format_tests.rs"]
mod tests;
