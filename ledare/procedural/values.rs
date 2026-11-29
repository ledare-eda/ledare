// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The values that every host gives a script, of its own types: the
//! parameters' messages and a quantity, as `p()` reads them
//! (proposals/done/procedural_schematics.md, "The interpreter", "Frozen
//! values").
//! Each holds Rust data, which a word reads back by downcasting the value
//! that it is given, and lives on the module's heap.

use std::fmt;
use std::sync::Arc;

use allocative::Allocative;
use starlark::starlark_simple_value;
use starlark::values::list::AllocList;
use starlark::values::{
    Heap, NoSerialize, ProvidesStaticType, StarlarkPagablePanic, StarlarkValue, Value,
    starlark_value,
};

use crate::reading::{MessageReading, QuantityReading, Reading};

/// `reading` as a value of the script's, a new one at each reading.
pub(crate) fn alloc<'v>(reading: &Reading, heap: Heap<'v>) -> Value<'v> {
    match reading {
        Reading::Int(value) => heap.alloc(*value),
        Reading::Bool(value) => Value::new_bool(*value),
        Reading::Str(value) => heap.alloc(value.as_str()),
        Reading::Float(value) => heap.alloc(*value),
        Reading::None => Value::new_none(),
        Reading::Quantity(quantity) => heap.alloc(QuantityValue(quantity.clone())),
        Reading::Message(message) => heap.alloc(MessageValue(message.clone())),
        Reading::List(items) => heap.alloc(AllocList(items.iter().map(|item| alloc(item, heap)))),
    }
}

/// A message of the parameters, `p()` or a field of it, whose attributes
/// are its fields that read.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub struct MessageValue(
    /// The message as `p()` read it.
    pub Arc<MessageReading>,
);

starlark_simple_value!(MessageValue);

impl fmt::Display for MessageValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<message {}>", self.0.full_name)
    }
}

#[starlark_value(type = "message")]
impl<'v> StarlarkValue<'v> for MessageValue {
    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        self.0
            .fields
            .get(attribute)
            .map(|reading| alloc(reading, heap))
    }

    fn has_attr(&self, attribute: &str, _heap: Heap<'v>) -> bool {
        self.0.fields.contains_key(attribute)
    }

    fn dir_attr(&self) -> Vec<String> {
        self.0.fields.keys().cloned().collect()
    }
}

/// A `ledare.Quantity` of the parameters, which `value_in` reads.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub struct QuantityValue(
    /// The quantity as `p()` read it.
    pub Arc<QuantityReading>,
);

starlark_simple_value!(QuantityValue);

impl fmt::Display for QuantityValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.0.value, &self.0.unit) {
            (Some(value), Some(unit)) => write!(f, "<quantity {value} {unit}>"),
            (Some(value), None) => write!(f, "<quantity {value}, without its unit>"),
            (None, Some(unit)) => write!(f, "<quantity in {unit}, without its value>"),
            (None, None) => write!(f, "<quantity without its value and its unit>"),
        }
    }
}

#[starlark_value(type = "quantity")]
impl<'v> StarlarkValue<'v> for QuantityValue {}
