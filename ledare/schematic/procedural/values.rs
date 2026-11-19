//! The values that the host gives a script, of its own types: the
//! parameters' messages, a quantity, a child, a port, an intent, a pin
//! left open and a dummy switch's size (proposals/done/procedural_schematics.md, "The interpreter", "Frozen
//! values").
//! Each holds Rust data, which a word reads back by downcasting the value
//! that it is given, and lives on the module's heap.

use std::fmt;
use std::sync::Arc;

use allocative::Allocative;
use circuit_rust_proto::ledare::{Port, port};
use declarations_rust_proto::ledare::procedural as proto;
use schematic_words::{MosfetSize, Net, edge_word};
use starlark::starlark_simple_value;
use starlark::values::list::AllocList;
use starlark::values::structs::AllocStruct;
use starlark::values::{
    Heap, NoSerialize, ProvidesStaticType, StarlarkPagablePanic, StarlarkValue, Value,
    starlark_value,
};

use crate::place::Place;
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
pub(crate) struct MessageValue(pub Arc<MessageReading>);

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
pub(crate) struct QuantityValue(pub Arc<QuantityReading>);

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

/// A child: the circuit of the child that the block's BUILD names for a
/// field of its parameters.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct ChildValue {
    /// The field of the block's parameters, `dac`.
    pub field: String,
    /// The ports of the child's module, in their order.
    pub ports: Arc<Vec<Port>>,
}

starlark_simple_value!(ChildValue);

impl fmt::Display for ChildValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<child {}>", self.field)
    }
}

/// A port's direction as a child's port reads it.
fn direction(port: &Port) -> Option<&'static str> {
    match port.direction.as_known()? {
        port::Direction::INPUT => Some("input"),
        port::Direction::OUTPUT => Some("output"),
        port::Direction::INOUT => Some("inout"),
        port::Direction::DIRECTION_UNSPECIFIED => None,
    }
}

/// A port's role as a child's port reads it.
fn role(port: &Port) -> Option<&'static str> {
    match port.role.as_known()? {
        port::Role::SIGNAL => Some("signal"),
        port::Role::SUPPLY => Some("supply"),
        port::Role::GROUND => Some("ground"),
        port::Role::BIAS => Some("bias"),
        port::Role::CLOCK => Some("clock"),
        port::Role::ROLE_UNSPECIFIED => None,
    }
}

#[starlark_value(type = "child")]
impl<'v> StarlarkValue<'v> for ChildValue {
    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        if attribute != "ports" {
            return None;
        }
        let text = |text: Option<&str>| match text {
            Some(text) => heap.alloc(text),
            None => Value::new_none(),
        };
        let ports = self.ports.iter().map(|port| {
            AllocStruct([
                ("name", heap.alloc(port.name.as_str())),
                ("direction", text(direction(port))),
                ("role", text(role(port))),
                ("edge", text(port.edge.as_known().and_then(edge_word))),
                (
                    "complement",
                    text(Some(port.complement.as_str()).filter(|name| !name.is_empty())),
                ),
            ])
        });
        Some(heap.alloc(AllocList(ports)))
    }

    fn has_attr(&self, attribute: &str, _heap: Heap<'v>) -> bool {
        attribute == "ports"
    }

    fn dir_attr(&self) -> Vec<String> {
        vec!["ports".to_string()]
    }
}

/// A port, as its word gives it: it states nothing until `ports` takes it.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct PortValue {
    /// The port as the circuit holds it.
    pub port: Port,
    /// `no_connect = True`.
    pub no_connect: bool,
    /// The call of its word.
    pub place: Place,
    /// Its index in the values that the words gave (`Recorder::given`).
    pub given: usize,
}

starlark_simple_value!(PortValue);

impl fmt::Display for PortValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<port {}>", self.port.name)
    }
}

#[starlark_value(type = "port")]
impl<'v> StarlarkValue<'v> for PortValue {}

/// An intent, as its word gives it: it states nothing until `intents`
/// takes it.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct IntentValue {
    /// Its word, `symmetric`.
    pub word: &'static str,
    /// The intent as the declarations hold it.
    pub intent: proto::declared_intent::Intent,
    /// The call of its word.
    pub place: Place,
    /// Its index in the values that the words gave (`Recorder::given`).
    pub given: usize,
}

starlark_simple_value!(IntentValue);

impl fmt::Display for IntentValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<intent {}>", self.word)
    }
}

#[starlark_value(type = "intent")]
impl<'v> StarlarkValue<'v> for IntentValue {}

/// A pin left open, `no_connect()` or `no_connect("spare")`.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct NoConnectValue {
    /// The net's name that it gives, if it gives one.
    pub name: Option<Net>,
}

starlark_simple_value!(NoConnectValue);

impl fmt::Display for NoConnectValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.name {
            Some(name) => write!(f, "no_connect({:?})", name.as_str()),
            None => write!(f, "no_connect()"),
        }
    }
}

#[starlark_value(type = "no_connect")]
impl<'v> StarlarkValue<'v> for NoConnectValue {}

/// A dummy switch's size, as `dummy_switch_size` gives it, which a
/// MOSFET's `size` takes.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct DummySizeValue(pub MosfetSize);

starlark_simple_value!(DummySizeValue);

impl fmt::Display for DummySizeValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let MosfetSize {
            width_nm,
            length_nm,
            fingers,
            multiplier,
        } = self.0;
        write!(
            f,
            "<dummy_switch_size w={width_nm} l={length_nm} fingers={fingers} \
             multiplier={multiplier}>"
        )
    }
}

#[starlark_value(type = "dummy_switch_size")]
impl<'v> StarlarkValue<'v> for DummySizeValue {}
