// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A block's parameters as a script reads them through `p()`
//! (proposals/done/procedural_schematics.md, "The reading of `p()`, `value_in`
//! and `child`"): each field that reads, by `file_format::fields`, as Rust data
//! that the script's values hold.

use std::collections::BTreeMap;
use std::sync::Arc;

use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage, Value};
use buffa_descriptor::{DescriptorPool, EnumIndex, FieldKind, ScalarType, SingularKind};
use file_format::LengthError;

/// A length, read as an int of nm.
pub(crate) const LENGTH: &str = "ledare.Length";
/// A quantity, read as a value that `value_in` reads.
pub(crate) const QUANTITY: &str = "ledare.Quantity";
/// A ratio, which has no reading until a script needs one.
const RATIO: &str = "ledare.Ratio";

/// A field's value as a script reads it.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    /// An `int32`, `int64` or `uint32`, or a `ledare.Length` in nm.
    Int(i64),
    /// A `bool`.
    Bool(bool),
    /// A `string`, or an enum's value by its name in lower case.
    Str(String),
    /// A `double`.
    Float(f64),
    /// A message field that is unset.
    None,
    /// A `ledare.Quantity`.
    Quantity(Arc<QuantityReading>),
    /// Another message.
    Message(Arc<MessageReading>),
    /// A repeated field, each element read as a field of its type.
    List(Vec<Reading>),
}

/// A message as a script reads it: the fields that read, by name.
#[derive(Debug, PartialEq)]
pub struct MessageReading {
    /// The message's full name, `ledare.MosfetSize`.
    pub full_name: String,
    /// Its fields that read; one that has no reading isn't among them.
    pub fields: BTreeMap<String, Reading>,
}

/// A `ledare.Quantity` as a script reads it, with what of it is set.
#[derive(Debug, PartialEq)]
pub struct QuantityReading {
    /// Its value, if set.
    pub value: Option<f64>,
    /// Its unit, if set.
    pub unit: Option<String>,
}

/// What a field's type reads as, or `None` for a type with no reading.
#[derive(Clone, Debug)]
enum Kind {
    Int,
    Bool,
    Str,
    Float,
    Enum(EnumIndex),
    Length,
    Quantity,
    Message(String),
}

fn kind(pool: &DescriptorPool, singular: &SingularKind) -> Option<Kind> {
    Some(match singular {
        SingularKind::Scalar(ScalarType::Int32 | ScalarType::Int64 | ScalarType::Uint32) => {
            Kind::Int
        }
        SingularKind::Scalar(ScalarType::Bool) => Kind::Bool,
        SingularKind::Scalar(ScalarType::String) => Kind::Str,
        SingularKind::Scalar(ScalarType::Double) => Kind::Float,
        SingularKind::Scalar(_) => return None,
        SingularKind::Enum(index) => Kind::Enum(*index),
        SingularKind::Message(index) => match pool.message(*index).full_name() {
            LENGTH => Kind::Length,
            QUANTITY => Kind::Quantity,
            RATIO => return None,
            name => Kind::Message(name.to_string()),
        },
    })
}

/// The parameters `message` as `p()` reads them, or why they don't read,
/// naming the field's path from `p()`: a length that holds no value or no
/// whole number of nm, or an enum's number that its enum doesn't name.
pub fn read_parameters(message: &DynamicMessage) -> Result<MessageReading, String> {
    let pool = message.pool();
    let full_name = message.message_descriptor().full_name().to_string();
    read_message(pool, &full_name, Some(message), "p()")
}

/// The message `full_name`, `message` where it is set, read at `path`.
fn read_message(
    pool: &DescriptorPool,
    full_name: &str,
    message: Option<&DynamicMessage>,
    path: &str,
) -> Result<MessageReading, String> {
    let mut fields = BTreeMap::new();
    for field in
        file_format::fields(pool, full_name).expect("the pool holds every message it links")
    {
        let (singular, repeated) = match &field.kind {
            FieldKind::Singular(singular) => (singular, false),
            FieldKind::List(singular) => (singular, true),
            FieldKind::Map { .. } => continue,
        };
        let Some(kind) = kind(pool, singular) else {
            continue;
        };
        let set = message.and_then(|message| message.field_by_number(field.number));
        let path = format!("{path}.{}", field.name);
        let reading = if repeated {
            let items: &[Value] = match set {
                Some(Value::List(items)) => items,
                _ => &[],
            };
            Reading::List(
                items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        read_value(
                            pool,
                            &kind,
                            Some(item),
                            &format!("{path}[{index}]"),
                            true,
                            None,
                        )
                    })
                    .collect::<Result<_, _>>()?,
            )
        } else {
            read_value(
                pool,
                &kind,
                set,
                &path,
                field.required,
                field.default.as_deref(),
            )?
        };
        fields.insert(field.name, reading);
    }
    Ok(MessageReading {
        full_name: full_name.to_string(),
        fields,
    })
}

/// A value of `kind`, `set` where it is set, at `path`: an unset scalar or
/// enum reads its default, an unset message `None`, or, where it is
/// `required`, one with no field set, as Python reads it.
fn read_value(
    pool: &DescriptorPool,
    kind: &Kind,
    set: Option<&Value>,
    path: &str,
    required: bool,
    default: Option<&str>,
) -> Result<Reading, String> {
    Ok(match (kind, set) {
        (Kind::Int, None) => Reading::Int(default.and_then(|d| d.parse().ok()).unwrap_or(0)),
        (Kind::Int, Some(Value::I32(value))) => Reading::Int((*value).into()),
        (Kind::Int, Some(Value::I64(value))) => Reading::Int(*value),
        (Kind::Int, Some(Value::U32(value))) => Reading::Int((*value).into()),
        (Kind::Bool, None) => Reading::Bool(default == Some("true")),
        (Kind::Bool, Some(Value::Bool(value))) => Reading::Bool(*value),
        (Kind::Str, None) => Reading::Str(default.unwrap_or_default().to_string()),
        (Kind::Str, Some(Value::String(value))) => Reading::Str(value.clone()),
        (Kind::Float, None) => Reading::Float(default.and_then(|d| d.parse().ok()).unwrap_or(0.0)),
        (Kind::Float, Some(Value::F64(value))) => Reading::Float(*value),
        (Kind::Enum(index), None) => Reading::Str(
            default
                .map(str::to_string)
                .or_else(|| {
                    let values = pool.enumeration(*index).values();
                    values.first().map(|value| value.name().to_string())
                })
                .unwrap_or_default()
                .to_lowercase(),
        ),
        (Kind::Enum(index), Some(Value::EnumNumber(number))) => {
            let enumeration = pool.enumeration(*index);
            match enumeration.value(*number) {
                Some(value) => Reading::Str(value.name().to_lowercase()),
                None => {
                    return Err(format!(
                        "`{path}` is {number}, which `{}` names no value",
                        enumeration.full_name()
                    ));
                }
            }
        }
        (Kind::Length, None) => Reading::None,
        (Kind::Length, Some(Value::Message(length))) => Reading::Int(length_nm(path, length)?),
        (Kind::Quantity, None) if !required => Reading::None,
        (Kind::Quantity, None) => Reading::Quantity(Arc::new(QuantityReading {
            value: None,
            unit: None,
        })),
        (Kind::Quantity, Some(Value::Message(quantity))) => {
            let field = |name: &str| {
                quantity
                    .message_descriptor()
                    .field_by_name(name)
                    .and_then(|field| quantity.field_by_number(field.number()))
            };
            Reading::Quantity(Arc::new(QuantityReading {
                value: match field("value") {
                    Some(Value::F64(value)) => Some(*value),
                    _ => None,
                },
                unit: match field("unit") {
                    Some(Value::String(unit)) => Some(unit.clone()),
                    _ => None,
                },
            }))
        }
        (Kind::Message(_), None) if !required => Reading::None,
        (Kind::Message(name), None) => {
            Reading::Message(Arc::new(read_message(pool, name, None, path)?))
        }
        (Kind::Message(name), Some(Value::Message(message))) => {
            Reading::Message(Arc::new(read_message(pool, name, Some(message), path)?))
        }
        (_, Some(other)) => {
            return Err(format!(
                "`{path}` reads as {other:?}, which its type doesn't hold"
            ));
        }
    })
}

/// A `ledare.Length` at `path` in nm, or why it isn't one, as Stick's
/// evaluation words it.
fn length_nm(path: &str, length: &DynamicMessage) -> Result<i64, String> {
    file_format::length_nm(length).map_err(|error| match error {
        LengthError::NoValue => format!("`{path}` is a length with no value"),
        LengthError::NotFinite(um) => format!("`{path}` is {um} µm, which is no length"),
        LengthError::NotWhole(um) => format!("`{path}` is {um} µm, which is no whole number of nm"),
        LengthError::Beyond64Bits(um) => {
            format!("`{path}` is {um} µm, a number of nm beyond 64 bits")
        }
    })
}

#[cfg(test)]
#[path = "reading_tests.rs"]
mod tests;
