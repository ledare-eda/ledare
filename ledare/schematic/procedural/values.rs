// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The values that the schematic's host gives a script, of its own types
//! beside the parameters' that every host gives (`procedural_host`): a
//! child, a port, an intent, a pin left open and a dummy switch's size
//! (proposals/done/procedural_schematics.md, "The interpreter", "Frozen
//! values").
//! Each holds Rust data, which a word reads back by downcasting the value
//! that it is given, and lives on the module's heap.

use std::fmt;
use std::sync::Arc;

use allocative::Allocative;
use circuit_rust_proto::ledare::{Port, port};
use declarations_rust_proto::ledare::procedural as proto;
use procedural_host::{Call, Place, no_keywords, str_of};
use schematic_geometry::GridPoint;
use schematic_words::{MosfetSize, Net, edge_word};
use starlark::environment::MethodsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::starlark_simple_value;
use starlark::values::dict::DictRef;
use starlark::values::list::AllocList;
use starlark::values::structs::AllocStruct;
use starlark::values::{
    Heap, NoSerialize, ProvidesStaticType, StarlarkPagablePanic, StarlarkValue, Value,
    starlark_value,
};

use crate::recorder::DeclaredPort;
use crate::symbol::SymbolSpec;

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

/// One port record as `child(...).ports` and `child(...).port_group(...)` return it.
fn port_record<'v>(port: &Port, heap: Heap<'v>) -> Value<'v> {
    let text = |text: Option<&str>| match text {
        Some(text) => heap.alloc(text),
        None => Value::new_none(),
    };
    heap.alloc(AllocStruct([
        ("name", heap.alloc(port.name.as_str())),
        ("direction", text(direction(port))),
        ("role", text(role(port))),
        ("edge", text(port.edge.as_known().and_then(edge_word))),
        (
            "complement",
            text(Some(port.complement.as_str()).filter(|name| !name.is_empty())),
        ),
        (
            "group",
            text(Some(port.group.as_str()).filter(|name| !name.is_empty())),
        ),
    ]))
}

#[starlark_module]
fn child_methods(builder: &mut MethodsBuilder) {
    /// The child's ports in declaration order, flat.
    #[starlark(attribute)]
    fn ports<'v>(this: &ChildValue, heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        let items: Vec<Value<'v>> = this.ports.iter().map(|p| port_record(p, heap)).collect();
        Ok(heap.alloc(AllocList(items)))
    }

    /// The ordered ports of the child's declared port group `name`.
    fn port_group<'v>(
        #[starlark(this)] this: &ChildValue,
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "port_group", kwargs)?;
        let name = str_of(&call, "name", name, "a port group's name, a str")?;
        let members = circuit::port_groups::lookup(&this.ports, name)
            .map_err(|missing| call.fail(format!("child `{}` has {missing}", this.field)))?;
        let heap = eval.heap();
        let items: Vec<Value<'v>> = members.iter().map(|p| port_record(p, heap)).collect();
        Ok(heap.alloc(AllocList(items)))
    }
}

starlark::methods_static!(CHILD_METHODS = child_methods);

#[starlark_value(type = "child")]
impl<'v> StarlarkValue<'v> for ChildValue {
    fn get_methods() -> Option<&'static starlark::environment::Methods> {
        Some(CHILD_METHODS.methods())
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

/// A port group, as `port_group` gives it: it states nothing until `ports`
/// takes it.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct PortGroupValue {
    /// The group's name.
    pub name: String,
    /// Its member ports in declaration order, each carrying `port.group == name`.
    pub ports: Vec<DeclaredPort>,
    /// The call of `port_group`.
    pub place: Place,
    /// Its index in the values that the words gave (`Recorder::given`).
    pub given: usize,
}

starlark_simple_value!(PortGroupValue);

impl fmt::Display for PortGroupValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<port_group {}>", self.name)
    }
}

#[starlark_value(type = "port_group")]
impl<'v> StarlarkValue<'v> for PortGroupValue {}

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

/// A block symbol, as `box`, `triangle`, `trapezoid` or `drawn` gives it: it
/// states nothing until `symbol` takes it.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct SymbolValue {
    /// Its word: `"box"`, `"triangle"`, `"trapezoid"` or `"drawn"`.
    pub word: &'static str,
    /// The symbol specification.
    pub spec: SymbolSpec,
    /// Its index in the values that the words gave (`Recorder::given`).
    pub given: usize,
}

starlark_simple_value!(SymbolValue);

impl fmt::Display for SymbolValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<symbol {}>", self.word)
    }
}

#[starlark_value(type = "symbol")]
impl<'v> StarlarkValue<'v> for SymbolValue {}

/// A symbol pin, as `pin` gives it: it states nothing until `drawn` takes it
/// in its `pins` dict.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct PinValue {
    /// Pin grid coordinate relative to the symbol's origin.
    pub at: GridPoint,
    /// Outward direction (`"left"`, `"right"`, `"up"` or `"down"`).
    pub direction: String,
    /// Its index in the values that the words gave (`Recorder::given`).
    pub given: usize,
}

starlark_simple_value!(PinValue);

impl fmt::Display for PinValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<pin ({}, {}) {}>", self.at.x, self.at.y, self.direction)
    }
}

#[starlark_value(type = "pin")]
impl<'v> StarlarkValue<'v> for PinValue {}
