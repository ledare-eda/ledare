// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a script names of its block's circuit: the words of the kinds,
//! `net`, `term`, `part`, `port` and `port_group`, and what the other words
//! read their references by (proposals/done/explicit_references.md).
//!
//! A net, a part and a part's terminal or port are of the block's own schematic, which a private
//! subcell's run reads whole, so each is looked up where its word is called,
//! and one that the schematic hasn't is refused there. A part may be a path
//! into a placed block, which the words that take one say. A port is the
//! block's own. `port` only spells it, and the interface that takes it looks
//! it up. A subcell has none: its interface names the nets that leave it
//! ([`crossing_of`]).
//!
//! A subcell's call carries a reference as its kind and its name
//! (calls.rs), and its run looks it up again ([`CIRCUIT`]).

use circuit::port_groups::{self, InstancePortMember};
use circuit_references::Leaf;
use circuit_rust_proto::ledare::module::Body;
use circuit_rust_proto::ledare::{Module, Netlist, Package, Port, port};
use procedural_host::{
    Call, Circuit, Field, Host, Record, ReferenceValue, nearest, no_keywords, pin_refused,
    record_value, reference_of, references_of, spelled, str_of,
};
use reference_kinds::{Kind, Reach, Reference, Wanted};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::dict::DictRef;
use starlark::values::list::{AllocList, ListRef};
use starlark::values::{Heap, Value};

use crate::host::{Inputs, Layout};

/// The name in `value`, `what` of `call`, a reference of `kind` to the
/// block's own.
pub(crate) fn name_of(
    call: &Call,
    what: &str,
    value: Value,
    kind: Kind,
) -> starlark::Result<String> {
    let wanted = Wanted {
        what,
        kinds: &[kind],
        reach: Reach::Local,
    };
    Ok(reference_of(call, value, wanted)?.name.clone())
}

/// The name in `value`, the first argument of `word`, an entry of an
/// interface: in the block's own layout a port that its schematic declares,
/// and in a subcell, which has no schematic and so no ports, a net of the
/// block that leaves it.
pub(crate) fn crossing_of(call: &Call, word: &str, value: Value) -> starlark::Result<String> {
    let kind = crossing_kind(Layout::of(call.host).inputs);
    let what = format!("`{word}`'s `port`");
    if let Some(ReferenceValue { reference, .. }) = ReferenceValue::from_value(value) {
        let why = match (kind, reference.kind) {
            (Kind::Net, Kind::OwnPort) => format!(
                "a subcell has no ports: name the net that leaves it, `{}`",
                Kind::Net.written(&reference.name)
            ),
            (Kind::OwnPort, Kind::Net) => format!(
                "the block's own layout names a port that its schematic declares, `{}`",
                Kind::OwnPort.written(if reference.name.contains('.') {
                    "inp"
                } else {
                    &reference.name
                })
            ),
            _ => String::new(),
        };
        if !why.is_empty() {
            return Err(call.fail(format!("{what} is `{reference}`: {why}")));
        }
    }
    name_of(call, &what, value, kind)
}

/// The kind of what an entry of the interface of `inputs`' layout names
/// ([`crossing_of`]).
pub(crate) fn crossing_kind(inputs: &Inputs) -> Kind {
    if inputs.part().is_some() {
        Kind::Net
    } else {
        Kind::OwnPort
    }
}

/// The names in `value`, `what` of `call`, a list of references of `kind`,
/// each reaching as far as `reach`.
pub(crate) fn names_of(
    call: &Call,
    what: &str,
    value: Value,
    kind: Kind,
    reach: Reach,
) -> starlark::Result<Vec<String>> {
    let member = format!("a member of {what}");
    let listed = ListRef::from_value(value).is_some();
    let wanted = Wanted {
        what: if listed { &member } else { what },
        kinds: &[kind],
        reach,
    };
    Ok((references_of(call, value, wanted)?.iter())
        .map(|reference| reference.name.clone())
        .collect())
}

/// The net `name` as a script's value.
pub(crate) fn net_value<'v>(name: &str, heap: Heap<'v>) -> Value<'v> {
    heap.alloc(ReferenceValue::new(Reference {
        kind: Kind::Net,
        name: name.to_string(),
    }))
}

/// What answers of the circuit that a layout script reads.
pub(crate) const CIRCUIT: Circuit = Circuit {
    resolve: |eval, reference| {
        let host = Host::of(eval);
        let inputs = Layout::of(host).inputs;
        if reference.kind == Kind::PortGroup {
            let members = own_group(inputs.module(), &reference.name)?;
            return Ok(eval
                .heap()
                .alloc(ReferenceValue::port_group(&reference.name, members)));
        }
        found(inputs, reference)?;
        Ok(eval.heap().alloc(ReferenceValue::new(reference.clone())))
    },
    port_group: |eval, part, group| {
        let call = Call::new(eval);
        let inputs = Layout::of(call.host).inputs;
        let group = str_of(&call, "name", group, "a port group's name, a str")?;
        let members = child_group(inputs, part, group).map_err(|why| call.fail(why))?;
        let heap = eval.heap();
        Ok(heap.alloc(AllocList(
            members.iter().map(|member| record_value(member, heap)),
        )))
    },
};

/// Looks `reference` up in the block's schematic, but a port, which the
/// interface that takes it looks up.
fn found(inputs: &Inputs, reference: &Reference) -> Result<(), String> {
    let module = inputs.module();
    match reference.kind {
        Kind::Net => match inputs.net_problem(&reference.name) {
            None => Ok(()),
            Some(why) => Err(why),
        },
        Kind::Part => part_found(inputs.package(), module, reference),
        Kind::Terminal | Kind::PartPort => connection_found(module, reference),
        _ => Ok(()),
    }
}

/// The netlist of `module`, if its body is one.
fn netlist(module: &Module) -> Option<&Netlist> {
    match &module.body {
        Some(Body::Netlist(netlist)) => Some(netlist),
        _ => None,
    }
}

/// Every part of `module`, its devices and then its instances.
fn parts(module: &Module) -> impl Iterator<Item = &str> {
    netlist(module).into_iter().flat_map(|netlist| {
        (netlist.devices.iter().map(|d| d.name.as_str()))
            .chain(netlist.instances.iter().map(|i| i.name.as_str()))
    })
}

/// Walks the path of `reference`, a part, from `module`: each component but
/// the last an instance, whose module holds the next.
fn part_found(package: &Package, module: &Module, reference: &Reference) -> Result<(), String> {
    let mut module = module;
    let mut names = reference.name.split('/').peekable();
    while let Some(name) = names.next() {
        if !parts(module).any(|part| part == name) {
            let hint = match nearest(name, parts(module)) {
                Some(near) => format!(": the nearest is `{near}`"),
                None => String::new(),
            };
            return Err(format!(
                "`{reference}`: {} has no part {name:?}{hint}",
                module.name
            ));
        }
        if names.peek().is_none() {
            break;
        }
        let instance =
            netlist(module).and_then(|netlist| netlist.instances.iter().find(|i| i.name == name));
        let Some(instance) = instance else {
            return Err(format!(
                "`{reference}`: {name} is a device of {}, and a path goes through blocks alone",
                module.name
            ));
        };
        module = (package.modules.iter())
            .find(|m| m.name == instance.module)
            .ok_or_else(|| {
                format!(
                    "`{reference}`: the circuit has no module {:?}, which {name} is of",
                    instance.module
                )
            })?;
    }
    Ok(())
}

/// Finds the part and its terminal or port that `reference` names in `module`,
/// and refuses the word of the one where the part has the other.
fn connection_found(module: &Module, reference: &Reference) -> Result<(), String> {
    let Ok(Leaf::Pin(pin)) = Leaf::parse(&reference.name) else {
        return Err(format!("`{reference}` names no connection of a part"));
    };
    let Some(netlist) = netlist(module) else {
        return Ok(());
    };
    let device = netlist.devices.iter().find(|d| d.name == pin.part);
    let instance = netlist.instances.iter().find(|i| i.name == pin.part);
    let (pins, had): (Vec<&str>, &str) = if let Some(device) = device {
        let terminals = circuit::devices::terminals(device).unwrap_or_default();
        let names = terminals.into_iter().map(|(terminal, _)| terminal);
        (names.collect(), "terminal")
    } else if let Some(instance) = instance {
        let names = instance.connections.iter().map(|c| c.port.as_str());
        (names.collect(), "port")
    } else {
        let hint = match nearest(pin.part, parts(module)) {
            Some(near) => format!(": the nearest is `{near}`"),
            None => String::new(),
        };
        return Err(format!(
            "`{reference}`: {} has no part {:?}{hint}",
            module.name, pin.part
        ));
    };
    if let Some(why) = (reference.kind).mistaken(&reference.name, pin.part, instance.is_some()) {
        return Err(why);
    }
    if pins.contains(&pin.pin) {
        return Ok(());
    }
    Err(format!(
        "`{reference}`: {} has no {had} {:?}, of {}",
        pin.part,
        pin.pin,
        pins.join(", ")
    ))
}

/// The members of the port group `name` of `module`, the block's own.
fn own_group(module: &Module, name: &str) -> Result<Vec<Record>, String> {
    let members = port_groups::lookup(&module.ports, name)
        .map_err(|missing| format!("{} has {missing}", module.name))?;
    Ok(members.iter().map(own_member).collect())
}

/// The members of the port group `group` of the block that `part` is, a
/// direct child, with the nets that the block joins them to.
fn child_group(inputs: &Inputs, part: &str, group: &str) -> Result<Vec<Record>, String> {
    let reference = Kind::Part.written(part);
    if part.contains('/') {
        return Err(format!(
            "`{reference}` is inside another block, which alone names its connections: read a \
             port group of a part of this block's own schematic"
        ));
    }
    let module = inputs.module();
    if netlist(module).is_some_and(|netlist| netlist.devices.iter().any(|d| d.name == part)) {
        return Err(format!(
            "`{reference}` is a device, and port groups belong to blocks"
        ));
    }
    let members = port_groups::instance_port_group(inputs.package(), module, part, group)
        .map_err(|error| error.to_string())?;
    Ok(members.iter().map(child_member).collect())
}

/// `text` as a str, or None where it is empty.
fn text(value: &str) -> Field {
    if value.is_empty() {
        Field::None
    } else {
        Field::Str(value.to_string())
    }
}

fn named(value: Option<&str>) -> Field {
    value.map_or(Field::None, |value| Field::Str(value.to_string()))
}

fn reference(kind: Kind, name: &str) -> Field {
    Field::Reference(Reference {
        kind,
        name: name.to_string(),
    })
}

/// A member of a group of the block's own: its name, its net, which every
/// port of a module is on, and what its declaration says.
fn own_member(port: &Port) -> Record {
    let mut record = vec![
        ("name", Field::Str(port.name.clone())),
        ("net", reference(Kind::Net, &port.name)),
    ];
    record.extend(declared(port));
    record
}

/// A member of a child's group: its name in the child, the net of the
/// parent's that it is on, None where it is open, its port of the part, and what the
/// child's declaration says, whose names are the child's.
fn child_member(member: &InstancePortMember) -> Record {
    let mut record = vec![
        ("name", Field::Str(member.port.name.clone())),
        (
            "net",
            (member.net).map_or(Field::None, |net| reference(Kind::Net, net)),
        ),
        ("port", reference(Kind::PartPort, &member.pin)),
    ];
    record.extend(declared(member.port));
    record
}

/// What a port's declaration says of it.
fn declared(port: &Port) -> Record {
    vec![
        ("direction", named(port_direction(port))),
        ("role", named(port_role(port))),
        ("complement", text(&port.complement)),
        ("group", text(&port.group)),
    ]
}

/// A port's direction as a layout script reads it.
fn port_direction(port: &Port) -> Option<&'static str> {
    match port.direction.as_known()? {
        port::Direction::INPUT => Some("input"),
        port::Direction::OUTPUT => Some("output"),
        port::Direction::INOUT => Some("inout"),
        port::Direction::DIRECTION_UNSPECIFIED => None,
    }
}

/// A port's role as a layout script reads it.
fn port_role(port: &Port) -> Option<&'static str> {
    match port.role.as_known()? {
        port::Role::SIGNAL => Some("signal"),
        port::Role::SUPPLY => Some("supply"),
        port::Role::GROUND => Some("ground"),
        port::Role::BIAS => Some("bias"),
        port::Role::CLOCK => Some("clock"),
        port::Role::ROLE_UNSPECIFIED => None,
    }
}

/// The reference that a call of `kind`'s word gives, looked up in the block's
/// schematic.
fn looked_up<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    kind: Kind,
    reach: Reach,
    name: Value<'v>,
    kwargs: DictRef<'v>,
) -> starlark::Result<Value<'v>> {
    let call = Call::new(eval);
    no_keywords(&call, kind.word(), kwargs)?;
    let reference = spelled(&call, kind, reach, name)?;
    found(Layout::of(call.host).inputs, &reference).map_err(|why| call.fail(why))?;
    Ok(eval.heap().alloc(ReferenceValue::new(reference)))
}

/// The words of the kinds, which a script's top level may call too.
#[starlark_module]
pub(crate) fn reference_words(builder: &mut GlobalsBuilder) {
    /// A net of the block's schematic, by its one name.
    fn net<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        looked_up(eval, Kind::Net, Reach::Local, name, kwargs)
    }

    /// A terminal of a device of the block's schematic, `"M1.d"`.
    fn term<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        looked_up(eval, Kind::Terminal, Reach::Local, name, kwargs)
    }

    /// A part of the block's schematic, a device or an instance, or by its
    /// path one inside a block that it places, `"X1/M1"`. An instance's
    /// `port_group(name)` gives its group's members.
    fn part<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        looked_up(eval, Kind::Part, Reach::Inside, name, kwargs)
    }

    /// No word of the host's: refused with those that a pin is called by.
    fn pin<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let _ = kwargs;
        Err(pin_refused(&Call::new(eval), name))
    }

    /// A port: of an instance of the block's schematic, `"X1.y"`, or the
    /// block's own, by its name or by its net.
    fn port<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "port", kwargs)?;
        let reference = match ReferenceValue::from_value(name) {
            Some(given) if given.reference.kind == Kind::Net => {
                let name = &given.reference.name;
                Kind::OwnPort.check(name, Reach::Local).map_err(|_| {
                    call.fail(format!(
                        "`port` is given `{}`, an internal net, which is no port of the block",
                        given.reference
                    ))
                })?;
                Reference {
                    kind: Kind::OwnPort,
                    name: name.clone(),
                }
            }
            _ => spelled(&call, Kind::OwnPort, Reach::Local, name)?,
        };
        if reference.kind == Kind::PartPort {
            found(Layout::of(call.host).inputs, &reference).map_err(|why| call.fail(why))?;
        }
        Ok(eval.heap().alloc(ReferenceValue::new(reference)))
    }

    /// The block's own ordered port group `name`, which holds its members in
    /// the order that the schematic declares.
    fn port_group<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "port_group", kwargs)?;
        let reference = spelled(&call, Kind::PortGroup, Reach::Local, name)?;
        let members = own_group(Layout::of(call.host).inputs.module(), &reference.name)
            .map_err(|why| call.fail(why))?;
        Ok(eval
            .heap()
            .alloc(ReferenceValue::port_group(&reference.name, members)))
    }
}
