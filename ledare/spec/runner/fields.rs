// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A walk of a decoded result's fields by its descriptor (proposals/done/looks.md,
//! step 4; "How the code is laid out"): each field that its message
//! declares, down to its leaves, with its path as a spec writes it, its kind,
//! its value and whether it is set. It reads a message that the runner's
//! `figures::decode_result` decoded and checked, so that what a look's
//! `figures.arrow` gives of a call is what the runner judged.
//!
//! The crate `spec_fields`, apart from `spec_runner`, whose program every
//! spec pool's planning runs, so that an edit of it runs no pool again.
//!
//! A leaf is a quantity (`ledare.Quantity`, or an exact length,
//! `ledare.Length`, in the unit that it holds it in), a number, a boolean or a
//! string, an enum's value its name. A message is walked into, a list's
//! elements each by its position, `cycles[1].reset_low`, and a map's entries
//! each by its key, in the keys' order, `voltages["tail"]`. A leaf that its
//! type left unset has no value: a field of explicit presence that isn't
//! set, a quantity without its value, and each leaf of a message that isn't
//! set, by its message's descriptor, but of a message that holds itself. A
//! scalar of implicit presence that isn't set is its default, as protobuf
//! reads it. A list or a map with no elements gives none.

use buffa::editions::FieldPresence;
use buffa_descriptor::reflect::{DynamicMessage, MapKey, ReflectMessage, Value as Field};
use buffa_descriptor::{
    DescriptorPool, FieldDescriptor, FieldKind, MessageIndex, ScalarType, SingularKind,
};

const QUANTITY: &str = "ledare.Quantity";
const LENGTH: &str = "ledare.Length";

/// What a leaf holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Quantity,
    Number,
    Boolean,
    String,
}

impl Kind {
    /// Its name, as `figures.arrow`'s `kind` writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Quantity => "quantity",
            Kind::Number => "number",
            Kind::Boolean => "boolean",
            Kind::String => "string",
        }
    }
}

/// A leaf's value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// A quantity's number and its unit.
    Quantity(f64, String),
    Number(f64),
    Boolean(bool),
    /// A string's text, or an enum's value's name.
    Text(String),
}

impl Value {
    /// Its number: a quantity's in its unit, a number, a boolean as 0 or 1;
    /// none of a string.
    pub fn number(&self) -> Option<f64> {
        match self {
            Value::Quantity(value, _) | Value::Number(value) => Some(*value),
            Value::Boolean(value) => Some(if *value { 1.0 } else { 0.0 }),
            Value::Text(_) => None,
        }
    }
}

/// A leaf of a result: its path as a spec writes it, its kind, and its
/// value, none where its type left it unset.
#[derive(Clone, Debug, PartialEq)]
pub struct Leaf {
    pub path: String,
    pub kind: Kind,
    pub value: Option<Value>,
}

impl Leaf {
    /// Whether its type set it.
    pub fn set(&self) -> bool {
        self.value.is_some()
    }
}

/// Every leaf of `message`, under `prefix`, a path's start, empty of a
/// result's own fields: in its descriptor's order, each list's elements in
/// theirs and each map's entries in their keys'.
pub fn leaves(message: &DynamicMessage, prefix: &str) -> Vec<Leaf> {
    let mut found = Vec::new();
    let mut walking = vec![message.message_index()];
    walk(
        message.pool(),
        message.message_index(),
        Some(message),
        prefix,
        &mut walking,
        &mut found,
    );
    found
}

/// `prefix` and `name` joined as a spec joins a path's parts.
fn joined(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}.{name}")
    }
}

/// A map's key as a spec writes it in a path: a string quoted, a number
/// and a boolean as Python writes them.
fn key_text(key: &MapKey) -> String {
    match key {
        MapKey::String(key) => spec_format::quote(key),
        MapKey::Bool(key) => if *key { "True" } else { "False" }.to_string(),
        MapKey::I32(key) => key.to_string(),
        MapKey::I64(key) => key.to_string(),
        MapKey::U32(key) => key.to_string(),
        MapKey::U64(key) => key.to_string(),
    }
}

/// The leaves of a message of `index`, `message` where it is set, under
/// `prefix`, each pushed onto `found`; `walking` the messages that hold it,
/// so that an unset message that holds itself is walked no further.
fn walk(
    pool: &DescriptorPool,
    index: MessageIndex,
    message: Option<&DynamicMessage>,
    prefix: &str,
    walking: &mut Vec<MessageIndex>,
    found: &mut Vec<Leaf>,
) {
    for field in pool.message(index).fields() {
        let path = joined(prefix, field.name());
        let set = message.and_then(|message| message.field_by_number(field.number()));
        match field.kind() {
            FieldKind::Singular(kind) => singular(pool, field, kind, set, path, walking, found),
            FieldKind::List(kind) => {
                if let Some(Field::List(elements)) = set {
                    for (position, element) in elements.iter().enumerate() {
                        let at = format!("{path}[{position}]");
                        element_of(pool, kind, element, at, walking, found);
                    }
                }
            }
            FieldKind::Map { value, .. } => {
                if let Some(Field::Map(map)) = set {
                    let mut entries: Vec<(&MapKey, &Field)> = map.iter().collect();
                    entries.sort_by(|a, b| a.0.cmp(b.0));
                    for (key, element) in entries {
                        let at = format!("{path}[{}]", key_text(key));
                        element_of(pool, value, element, at, walking, found);
                    }
                }
            }
        }
    }
}

/// The leaves of an element of a list or a map's value, `element`, of
/// `kind`, at `path`.
fn element_of(
    pool: &DescriptorPool,
    kind: SingularKind,
    element: &Field,
    path: String,
    walking: &mut Vec<MessageIndex>,
    found: &mut Vec<Leaf>,
) {
    match (kind, element) {
        (SingularKind::Message(index), Field::Message(inner)) => {
            message_leaves(pool, index, Some(inner), path, walking, found);
        }
        (kind, element) => {
            if let Some((leaf_kind, value)) = scalar(pool, kind, Some(element)) {
                found.push(Leaf {
                    path,
                    kind: leaf_kind,
                    value,
                });
            }
        }
    }
}

/// The leaves of a singular field `field` of `kind`, `set` where it is set,
/// at `path`.
fn singular(
    pool: &DescriptorPool,
    field: &FieldDescriptor,
    kind: SingularKind,
    set: Option<&Field>,
    path: String,
    walking: &mut Vec<MessageIndex>,
    found: &mut Vec<Leaf>,
) {
    if let SingularKind::Message(index) = kind {
        let inner = match set {
            Some(Field::Message(inner)) => Some(inner),
            _ => None,
        };
        message_leaves(pool, index, inner, path, walking, found);
        return;
    }
    // A scalar of implicit presence that isn't set is its default; one of
    // explicit presence, unset.
    let read = match set {
        Some(value) => Some(value.clone()),
        None if field.presence() == FieldPresence::Implicit => default_of(kind),
        None => None,
    };
    if let Some((leaf_kind, value)) = scalar(pool, kind, read.as_ref()) {
        found.push(Leaf {
            path,
            kind: leaf_kind,
            value,
        });
    }
}

/// The leaves of a message of `index`, `inner` where it is set, at `path`:
/// a quantity's or a length's one, else its fields', walked no further
/// where it is unset and holds itself.
fn message_leaves(
    pool: &DescriptorPool,
    index: MessageIndex,
    inner: Option<&DynamicMessage>,
    path: String,
    walking: &mut Vec<MessageIndex>,
    found: &mut Vec<Leaf>,
) {
    let full_name = pool.message(index).full_name();
    if full_name == QUANTITY || full_name == LENGTH {
        found.push(Leaf {
            path,
            kind: Kind::Quantity,
            value: inner.and_then(|inner| {
                if full_name == QUANTITY {
                    quantity_of(inner)
                } else {
                    length_of(inner)
                }
            }),
        });
        return;
    }
    if inner.is_none() && walking.contains(&index) {
        return;
    }
    walking.push(index);
    walk(pool, index, inner, &path, walking, found);
    walking.pop();
}

/// The default of a scalar of implicit presence that isn't set.
fn default_of(kind: SingularKind) -> Option<Field> {
    Some(match kind {
        SingularKind::Scalar(scalar) => match scalar {
            ScalarType::Bool => Field::Bool(false),
            ScalarType::String => Field::String(String::new()),
            ScalarType::Bytes => Field::Bytes(Vec::new()),
            ScalarType::Double => Field::F64(0.0),
            ScalarType::Float => Field::F32(0.0),
            ScalarType::Int64 | ScalarType::Sint64 | ScalarType::Sfixed64 => Field::I64(0),
            ScalarType::Uint64 | ScalarType::Fixed64 => Field::U64(0),
            ScalarType::Uint32 | ScalarType::Fixed32 => Field::U32(0),
            _ => Field::I32(0),
        },
        SingularKind::Enum(_) => Field::EnumNumber(0),
        SingularKind::Message(_) => return None,
    })
}

/// The kind and the value of a scalar of `kind`, `value` where it has one;
/// none of a message, which is walked into.
fn scalar(
    pool: &DescriptorPool,
    kind: SingularKind,
    value: Option<&Field>,
) -> Option<(Kind, Option<Value>)> {
    let leaf_kind = match kind {
        SingularKind::Message(_) => return None,
        SingularKind::Enum(_) => Kind::String,
        SingularKind::Scalar(ScalarType::Bool) => Kind::Boolean,
        SingularKind::Scalar(ScalarType::String | ScalarType::Bytes) => Kind::String,
        SingularKind::Scalar(_) => Kind::Number,
    };
    let read = value.and_then(|value| match value {
        Field::Bool(value) => Some(Value::Boolean(*value)),
        Field::I32(value) => Some(Value::Number(f64::from(*value))),
        Field::I64(value) => Some(Value::Number(*value as f64)),
        Field::U32(value) => Some(Value::Number(f64::from(*value))),
        Field::U64(value) => Some(Value::Number(*value as f64)),
        Field::F32(value) => Some(Value::Number(f64::from(*value))),
        Field::F64(value) => Some(Value::Number(*value)),
        Field::String(value) => Some(Value::Text(value.clone())),
        Field::Bytes(value) => Some(Value::Text(String::from_utf8_lossy(value).into_owned())),
        Field::EnumNumber(number) => Some(Value::Text(match kind {
            SingularKind::Enum(index) => pool
                .enumeration(index)
                .value(*number)
                .map_or_else(|| number.to_string(), |found| found.name().to_string()),
            _ => number.to_string(),
        })),
        Field::Message(_) | Field::List(_) | Field::Map(_) => None,
    });
    Some((leaf_kind, read))
}

/// The field `name` of `message`, where it is set.
fn named<'m>(message: &'m DynamicMessage, name: &str) -> Option<&'m Field> {
    message
        .message_descriptor()
        .field_by_name(name)
        .and_then(|field| message.field_by_number(field.number()))
}

/// A quantity's number and unit, where both are set.
fn quantity_of(message: &DynamicMessage) -> Option<Value> {
    match (named(message, "value"), named(message, "unit")) {
        (Some(Field::F64(value)), Some(Field::String(unit))) => {
            Some(Value::Quantity(*value, unit.clone()))
        }
        _ => None,
    }
}

/// An exact length's number, in the unit that it holds it in, `nm` or
/// `um`, where one is set.
fn length_of(message: &DynamicMessage) -> Option<Value> {
    match (named(message, "nm"), named(message, "um")) {
        (Some(Field::I64(nm)), _) => Some(Value::Quantity(*nm as f64, "nm".to_string())),
        (_, Some(Field::F64(um))) => Some(Value::Quantity(*um, "um".to_string())),
        _ => None,
    }
}
