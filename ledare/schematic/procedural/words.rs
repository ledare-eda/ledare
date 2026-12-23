// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The host's words, as `#[starlark_module]` functions
//! (proposals/done/procedural_schematics.md, "The words"). A word takes what it
//! takes by position by position alone and the rest by keyword alone, as its
//! `**kwargs`, which every word takes, one that takes no keyword too; and
//! each argument as a `Value` whose type it checks itself. So every refusal
//! of an argument, an unknown keyword's included, is in the host's words,
//! and the crate words a call's arity alone. A call, and the refusals that
//! every host's words share, are `procedural_host`'s, as are the words that
//! every host gives, `p` and `value_in`.
//!
//! What a word is, its port's direction and role, its device's kind, connections
//! and sizes, what it takes by keyword and its defaults, and the messages
//! that it declares, is the vocabulary's, the crate `schematic_words`
//! (proposals/done/schematic_format.md, "The words, shared"); reading a call's
//! arguments as Starlark's values, and where its errors stand, is the
//! host's. The macro needs each function's name when it compiles, so the
//! host names its words itself, and its test holds them, with every host's,
//! to the vocabulary's tables, every one and no other but its own (`p`,
//! `value_in`, `child`, `ports`, `intents`, `symbol`, `box`, `triangle`,
//! `trapezoid`, `drawn`, `symbol_pin`, `instance` and `no_connect`), and the
//! words of the kinds of reference that a schematic takes, `net`, `term`,
//! `part` and `port`.

use std::collections::BTreeMap;

use circuit_references::ConnectionForm;
use declarations_rust_proto::ledare::procedural as proto;
use procedural_host::{
    Call, Keywords, MessageValue, Reading, ReferenceValue, bool_of, described, known_keywords,
    listed, no_keywords, pin_refused, reference_of, reference_word, references_of, str_of, strs,
};
use reference_kinds::{Kind, Reach, Wanted};
use schematic_geometry as sg;
use schematic_words::{
    AGING_CRITICAL, BIAS, CAPACITOR, CLOCK, COPIES, DIODE, DUMMY_SWITCH, DUMMY_SWITCH_SIZE,
    DeviceWord, FORWARD_BIASED, GROUND, GroupWord, INOUT, INP, Keyword, MosfetSize, NMOS, Name,
    Net, NetWord, OUT, PARASITIC_SYMMETRY, PMOS, PORT_GROUP, PairWord, PortWord, PresetWord,
    RESISTOR, Ratio, SIZE, SUPPLY, Size, SizeDefault, SizeRefused, Sizes,
};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::none::NoneType;
use starlark::values::tuple::TupleRef;
use starlark::values::{UnpackValue, Value};

use crate::host::Schematic;
use crate::recorder::{Body, DeclaredPort, DeclaredPortGroup, Gave, Intent, Part};
use crate::symbol::{DeclaredSymbol, SymbolSpec};
use crate::values::{
    ChildValue, DummySizeValue, IntentValue, NoConnectValue, PinValue, PortGroupValue, PortValue,
    SymbolValue,
};

/// The names of `keywords`, in their order.
fn names(keywords: &[Keyword]) -> Vec<&'static str> {
    keywords.iter().map(|keyword| keyword.name).collect()
}

/// A part's name, of its form.
fn part_name(call: &Call, value: Value) -> starlark::Result<Name> {
    let name = str_of(call, "name", value, "a part's name, a str")?;
    Name::part(name).map_err(|refused| call.fail(refused.to_string()))
}

/// A part's name, unless the module has a part of that name already.
fn new_part_name(call: &Call, value: Value) -> starlark::Result<Name> {
    let name = part_name(call, value)?;
    let first = Schematic::of(call.host)
        .recorder
        .borrow()
        .part(name.as_str())
        .map(|part| call.line(&part.place));
    if let Some(line) = first {
        return Err(call.fail(format!(
            "the part `{}` is stated twice, first at line {line}",
            name.as_str()
        )));
    }
    Ok(name)
}

/// A port's name, of its form.
fn port_name(call: &Call, value: Value) -> starlark::Result<Name> {
    let name = str_of(call, "name", value, "a port's name, a str")?;
    Name::port(name).map_err(|refused| call.fail(refused.to_string()))
}

/// A net's name, of its form.
fn net_name(call: &Call, name: &str) -> starlark::Result<Net> {
    Net::new(name).map_err(|refused| call.fail(refused.to_string()))
}

/// An int, the keyword `keyword`, which the circuit holds in `bits` bits:
/// `wanted` says what it is where it isn't an int.
fn int_of(
    call: &Call,
    keyword: &str,
    value: Value,
    bits: u32,
    wanted: &str,
) -> starlark::Result<i64> {
    if value.get_type() != "int" {
        return Err(call.fail(format!("`{keyword}` is {}: {wanted}", described(value))));
    }
    let fits = match i64::unpack_value(value) {
        Ok(Some(number)) if bits == 64 => Some(number),
        Ok(Some(number)) => i32::try_from(number).ok().map(i64::from),
        _ => None,
    };
    fits.ok_or_else(|| {
        call.fail(format!(
            "`{keyword}` is {}, beyond the {bits} bits that a circuit holds",
            value.to_str()
        ))
    })
}

/// `value`, the argument that a message calls `what`, as the name of a
/// reference of `kind`. A port's is of a schematic port's narrower form.
fn named(call: &Call, what: &str, value: Value, kind: Kind) -> starlark::Result<String> {
    let wanted = Wanted {
        what,
        kinds: &[kind],
        reach: Reach::Local,
    };
    let name = &reference_of(call, value, wanted)?.name;
    if kind == Kind::OwnPort {
        Name::port(name).map_err(|refused| call.fail(refused.to_string()))?;
    }
    Ok(name.clone())
}

/// `value`, the argument that a message calls `what`, as the names of a list
/// of references of `kind`.
fn all_named(call: &Call, what: &str, value: Value, kind: Kind) -> starlark::Result<Vec<String>> {
    let wanted = Wanted {
        what,
        kinds: &[kind],
        reach: Reach::Local,
    };
    Ok((references_of(call, value, wanted)?.iter())
        .map(|reference| reference.name.clone())
        .collect())
}

/// The keyword `keyword` of a call of `word`, which it takes, as the name of
/// a reference of `kind`.
fn required_named(
    call: &Call,
    word: &str,
    keywords: &Keywords,
    keyword: &str,
    kind: Kind,
) -> starlark::Result<String> {
    let Some(value) = keywords.get(keyword) else {
        return Err(call.fail(format!("`{word}` takes `{keyword} = `, which is left out")));
    };
    named(call, &format!("`{keyword}`"), value, kind)
}

/// The connection `connection` of the part `part`, on `value`: a net, or
/// `no_connect()`'s value, which puts it on a net of its own, by the name that
/// it gives or `<part>.<connection>`.
fn connection(
    call: &Call,
    part: &Name,
    connection: &str,
    value: Value,
) -> starlark::Result<proto::Connection> {
    if let Some(open) = NoConnectValue::from_value(value) {
        return Ok(schematic_words::open_connection(
            part,
            connection,
            open.name.clone(),
        ));
    }
    if ReferenceValue::from_value(value).is_none() && value.unpack_str().is_none() {
        return Err(call.fail(format!(
            "`{connection}` is {}: a connection is on a net, `net(\"...\")`, or `no_connect()` where it is \
             left open",
            described(value)
        )));
    }
    let net = named(call, &format!("`{connection}`"), value, Kind::Net)?;
    Ok(schematic_words::connection(
        connection,
        net_name(call, &net)?,
    ))
}

/// The port that `word` gives, named `name`, with the keywords `kwargs`.
fn port_word<'v>(
    word: &PortWord,
    name: Value<'v>,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let call = Call::new(eval);
    let name = port_name(&call, name)?;
    let keywords = Keywords::new(kwargs);
    known_keywords(&call, word.word, &keywords, &names(word.keywords()))?;
    let complement = match keywords.given("complement") {
        None => None,
        Some(complement) => {
            let name = named(&call, "`complement`", complement, Kind::OwnPort)?;
            Some(Name::port(&name).map_err(|refused| call.fail(refused.to_string()))?)
        }
    };
    let no_connect = match keywords.get("no_connect") {
        None => false,
        Some(value) => bool_of(&call, "no_connect", value)?,
    };
    let port = word.port(name, complement);
    let given = Schematic::of(call.host)
        .recorder
        .borrow_mut()
        .give(Gave::Port(port.name.clone()), &call.place);
    Ok(eval.heap().alloc(PortValue {
        port,
        no_connect,
        place: call.place,
        given,
    }))
}

/// What a size is, where it is of another type.
fn wanted(size: Size) -> &'static str {
    match size {
        Size::Width | Size::Length => "a size is an int of nm, as `p()` reads a length",
        Size::Fingers | Size::Multiplier => "a count is an int",
    }
}

/// `value`, the argument `size`, as a `ledare.MosfetSize` of `p()`, each
/// of its four fields set; `wanted` says what it is where it isn't one.
fn mosfet_size(call: &Call, value: Value, wanted: &str) -> starlark::Result<MosfetSize> {
    let message = MessageValue::from_value(value)
        .filter(|message| message.0.full_name == MosfetSize::FULL_NAME);
    let Some(message) = message else {
        let what = match MessageValue::from_value(value) {
            Some(other) => format!("a `{}`", other.0.full_name),
            None => described(value),
        };
        return Err(call.fail(format!("`size` is {what}: {wanted}")));
    };
    MosfetSize::read(|size| match message.0.fields.get(size.keyword()) {
        Some(Reading::Int(value)) => Some(*value),
        _ => None,
    })
    .map_err(|unset| call.fail(unset.to_string()))
}

/// Records the device that `word` states, named `name`, of the class `class`,
/// with its connections and sizes by keyword.
fn device_word<'v>(
    word: &DeviceWord,
    name: Value<'v>,
    class: Value<'v>,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<NoneType> {
    let call = Call::new(eval);
    let name = new_part_name(&call, name)?;
    let class = str_of(
        &call,
        "class",
        class,
        "a device's class, a str, by the name that the PDK's descriptor gives it",
    )?
    .to_string();
    let keywords = Keywords::new(kwargs);
    let sizes: Vec<&str> = word.sizes.iter().map(|size| size.size.keyword()).collect();
    let by_size = names(word.by_size);
    let known: Vec<&str> = word
        .terminals
        .iter()
        .copied()
        .chain(sizes.iter().copied())
        .chain(by_size.iter().copied())
        .collect();
    if let Some(unknown) = keywords.unknown(&known) {
        let or = if by_size.is_empty() {
            String::new()
        } else {
            format!(", or {}", listed(&by_size))
        };
        return Err(call.fail(format!(
            "`{}` takes no `{unknown}`: its terminals are {}, and its size {}{or}",
            word.word,
            listed(word.terminals),
            listed(&sizes),
        )));
    }
    let mut connections = Vec::new();
    for terminal in word.terminals {
        let Some(value) = keywords.get(terminal) else {
            return Err(call.fail(format!(
                "`{}` takes `{terminal} = `, which is left out",
                word.word
            )));
        };
        connections.push(connection(&call, &name, terminal, value)?);
    }
    let mut given = Sizes::default();
    let copies = keywords.get(COPIES.name);
    if let Some(size) = keywords.get(SIZE.name) {
        if let Some(also) = sizes.iter().find(|size| keywords.get(size).is_some()) {
            return Err(call.fail(format!(
                "`size` is in place of {}, and the call gives `{also}` too",
                listed(&sizes)
            )));
        }
        let read = match DummySizeValue::from_value(size) {
            Some(_) if copies.is_some() => {
                return Err(call.fail(format!(
                    "`{}` takes no `copies` beside it: its ratio says how wide the dummy is, \
                     and its multiplier is its switch's",
                    DUMMY_SWITCH_SIZE.word
                )));
            }
            Some(dummy) => dummy.0,
            None => mosfet_size(
                &call,
                size,
                "a `ledare.MosfetSize` of `p()`, or what `dummy_switch_size` gives",
            )?,
        };
        let read = match copies {
            None => read,
            Some(copies) => {
                let copies = int_of(&call, COPIES.name, copies, 32, wanted(Size::Multiplier))?;
                read.copies(copies)
                    .map_err(|refused| call.fail(refused.to_string()))?
            }
        };
        given = read.sizes();
    } else {
        if copies.is_some() {
            return Err(call.fail(
                "`copies` stands beside `size` alone: where a part takes its sizes by keyword, \
                 `multiplier` says it",
            ));
        }
        for keyword in word.sizes {
            let size = keyword.size;
            let value = match keywords.get(size.keyword()) {
                None => match keyword.default {
                    SizeDefault::Required => {
                        let left_out = SizeRefused::LeftOut {
                            word: word.word,
                            size,
                        };
                        return Err(call.fail(left_out.to_string()));
                    }
                    SizeDefault::ClassOwn | SizeDefault::One => continue,
                },
                Some(value) if value.is_none() && keyword.default == SizeDefault::ClassOwn => {
                    continue;
                }
                Some(value) => int_of(&call, size.keyword(), value, size.bits(), wanted(size))?,
            };
            given.set(size, value);
        }
    }
    let device = word
        .device(class, connections, given)
        .map_err(|refused| call.fail(refused.to_string()))?;
    Schematic::of(call.host)
        .recorder
        .borrow_mut()
        .parts
        .push(Part {
            name: name.into(),
            place: call.place,
            body: Body::Device(device),
        });
    Ok(NoneType)
}

/// The intent `intent` that `word` gives, as a value that `intents` takes.
fn intent_value<'v>(
    call: Call,
    word: &'static str,
    intent: proto::declared_intent::Intent,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let given = Schematic::of(call.host)
        .recorder
        .borrow_mut()
        .give(Gave::Intent(word), &call.place);
    Ok(eval.heap().alloc(IntentValue {
        word,
        intent,
        place: call.place,
        given,
    }))
}

/// The preset that `word` states over `members`, with its `electrical`
/// and `without` as given.
fn preset_word<'v>(
    word: PresetWord,
    members: Value<'v>,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let call = Call::new(eval);
    let table = word.word();
    let members = all_named(&call, "`members`", members, Kind::Part)?;
    let keywords = Keywords::new(kwargs);
    known_keywords(&call, table.word, &keywords, &names(table.keywords))?;
    let electrical = match keywords.given("electrical") {
        None => None,
        Some(value) => Some(strs(
            &call,
            "electrical",
            value,
            "None, for the preset's own, or a list of electrical intents' names",
        )?),
    };
    let without = match keywords.get("without") {
        None => None,
        Some(value) => Some(strs(
            &call,
            "without",
            value,
            "a list of geometric intents' names",
        )?),
    };
    let intent = word.intent(members, electrical, without);
    intent_value(call, table.word, intent, eval)
}

#[starlark_module]
fn words(builder: &mut GlobalsBuilder) {
    /// The child that the block's BUILD names for the field `field`: its
    /// built circuit, whose `ports` are its module's.
    fn child<'v>(
        #[starlark(require = pos)] field: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "child", kwargs)?;
        let field = str_of(&call, "field", field, "a field's name, a str")?;
        let Some(ports) = Schematic::of(call.host).child(field) else {
            let fields: Vec<&str> = Schematic::of(call.host).child_fields().collect();
            let named = if fields.is_empty() {
                "it names no `children`".to_string()
            } else {
                format!("its `children` are {}", listed(&fields))
            };
            return Err(call.fail(format!(
                "the block's BUILD names no child `{field}`: {named}"
            )));
        };
        Ok(eval.heap().alloc(ChildValue {
            field: field.to_string(),
            ports: ports.clone(),
        }))
    }

    /// A named ordered group of ports, for `ports([...])`.
    fn port_group<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] ports: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, PORT_GROUP, kwargs)?;
        let name = str_of(&call, "name", name, "a port group's name, a str")?;
        let name = Name::port_group(name).map_err(|refused| call.fail(refused.to_string()))?;
        const WANTED: &str = "a list of ports, as `inp(\"a\")` gives one";
        let Some(list) = ListRef::from_value(ports) else {
            return Err(call.fail(format!(
                "`port_group`'s `ports` is {}: {WANTED}",
                described(ports)
            )));
        };
        if list.is_empty() {
            return Err(call.fail(format!(
                "port group `{}` has no ports: a port group must contain at least one port",
                name.as_str()
            )));
        }
        let mut declared: Vec<DeclaredPort> = Vec::with_capacity(list.len());
        let mut taken: Vec<usize> = Vec::with_capacity(list.len());
        {
            let recorder = Schematic::of(call.host).recorder.borrow();
            for item in list.content() {
                if PortGroupValue::from_value(*item).is_some() {
                    return Err(call.fail("`port_group` can't contain another `port_group`"));
                }
                let Some(port) = PortValue::from_value(*item) else {
                    return Err(
                        call.fail(format!("`port_group` holds {}: {WANTED}", described(*item)))
                    );
                };
                if taken.contains(&port.given) || recorder.given[port.given].taken {
                    let line = call.line(&port.place);
                    return Err(call.fail(format!(
                        "the port `{}` of line {line} is used more than once: each port \
                         declaration is used once",
                        port.port.name
                    )));
                }
                if let Some(first) = declared.iter().find(|p| p.port.name == port.port.name) {
                    let line = call.line(&first.place);
                    return Err(call.host.fail(
                        &port.place,
                        format!(
                            "the port `{}` is stated twice, first at line {line}",
                            port.port.name
                        ),
                    ));
                }
                let mut grouped = port.port.clone();
                grouped.group = name.as_str().to_string();
                declared.push(DeclaredPort {
                    port: grouped,
                    no_connect: port.no_connect,
                    place: port.place.clone(),
                });
                taken.push(port.given);
            }
        }
        let mut recorder = Schematic::of(call.host).recorder.borrow_mut();
        for given in taken {
            recorder.given[given].taken = true;
        }
        let given = recorder.give(Gave::PortGroup(name.as_str().to_string()), &call.place);
        Ok(eval.heap().alloc(PortGroupValue {
            name: name.into(),
            ports: declared,
            place: call.place,
            given,
        }))
    }

    /// The module's ports, in its order; called once.
    fn ports<'v>(
        #[starlark(require = pos)] ports: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let call = Call::new(eval);
        no_keywords(&call, "ports", kwargs)?;
        let first = Schematic::of(call.host)
            .recorder
            .borrow()
            .ports
            .as_ref()
            .map(|(_, place)| call.line(place));
        if let Some(line) = first {
            return Err(call.fail(format!("`ports` is called once, and was at line {line}")));
        }
        const WANTED: &str = "a list of ports or port groups, as `inp(\"a\")` or \
                              `port_group(\"g\", [...])` gives one";
        let Some(list) = ListRef::from_value(ports) else {
            return Err(call.fail(format!("`ports` is {}: {WANTED}", described(ports))));
        };
        let mut declared: Vec<DeclaredPort> = Vec::new();
        let mut declared_groups: Vec<DeclaredPortGroup> = Vec::new();
        let mut group_places: BTreeMap<String, procedural_host::Place> = BTreeMap::new();
        let mut taken: Vec<usize> = Vec::new();
        {
            let recorder = Schematic::of(call.host).recorder.borrow();
            for item in list.content() {
                if let Some(port) = PortValue::from_value(*item) {
                    if taken.contains(&port.given) || recorder.given[port.given].taken {
                        let line = call.line(&port.place);
                        return Err(call.fail(format!(
                            "the port `{}` of line {line} is used more than once: each port \
                             declaration is used once",
                            port.port.name
                        )));
                    }
                    if let Some(first) = declared.iter().find(|p| p.port.name == port.port.name) {
                        let line = call.line(&first.place);
                        return Err(call.host.fail(
                            &port.place,
                            format!(
                                "the port `{}` is stated twice, first at line {line}",
                                port.port.name
                            ),
                        ));
                    }
                    declared.push(DeclaredPort {
                        port: port.port.clone(),
                        no_connect: port.no_connect,
                        place: port.place.clone(),
                    });
                    taken.push(port.given);
                } else if let Some(group) = PortGroupValue::from_value(*item) {
                    if taken.contains(&group.given) || recorder.given[group.given].taken {
                        let line = call.line(&group.place);
                        return Err(call.fail(format!(
                            "`ports` holds the port group `{}` of line {line} more than once: \
                             each port group is stated once",
                            group.name
                        )));
                    }
                    if let Some(first) = group_places.get(&group.name) {
                        let line = call.line(first);
                        return Err(call.host.fail(
                            &group.place,
                            format!(
                                "the port group `{}` is stated twice, first at line {line}",
                                group.name
                            ),
                        ));
                    }
                    group_places.insert(group.name.clone(), group.place.clone());
                    declared_groups.push(DeclaredPortGroup {
                        name: group.name.clone(),
                        place: group.place.clone(),
                    });
                    for port in &group.ports {
                        if let Some(first) = declared.iter().find(|p| p.port.name == port.port.name)
                        {
                            let line = call.line(&first.place);
                            return Err(call.host.fail(
                                &port.place,
                                format!(
                                    "the port `{}` is stated twice, first at line {line}",
                                    port.port.name
                                ),
                            ));
                        }
                        declared.push(port.clone());
                    }
                    taken.push(group.given);
                } else {
                    return Err(call.fail(format!("`ports` holds {}: {WANTED}", described(*item))));
                }
            }
        }
        let mut recorder = Schematic::of(call.host).recorder.borrow_mut();
        for given in taken {
            recorder.given[given].taken = true;
        }
        recorder.ports = Some((declared, call.place));
        recorder.port_groups = declared_groups;
        Ok(NoneType)
    }

    /// The module's intents, in the list's order; called at most once.
    fn intents<'v>(
        #[starlark(require = pos)] intents: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let call = Call::new(eval);
        no_keywords(&call, "intents", kwargs)?;
        let first = Schematic::of(call.host)
            .recorder
            .borrow()
            .intents_place
            .as_ref()
            .map(|place| call.line(place));
        if let Some(line) = first {
            return Err(call.fail(format!(
                "`intents` is called once at most, and was at line {line}"
            )));
        }
        const WANTED: &str =
            "a list of intents, as `symmetric(part(\"M1\"), part(\"M2\"))` gives one";
        let Some(list) = ListRef::from_value(intents) else {
            return Err(call.fail(format!("`intents` is {}: {WANTED}", described(intents))));
        };
        let mut stated: Vec<&IntentValue> = Vec::new();
        for (index, item) in list.content().iter().enumerate() {
            let Some(intent) = IntentValue::from_value(*item) else {
                return Err(call.fail(format!(
                    "`intents` holds {} at index {index}: {WANTED}",
                    described(*item)
                )));
            };
            if let Some(first) = stated.iter().position(|s| s.given == intent.given) {
                return Err(call.fail(format!(
                    "`intents` holds the `{}` of line {} at index {first} and again at \
                     {index}: each intent is stated once",
                    intent.word,
                    call.line(&intent.place)
                )));
            }
            stated.push(intent);
        }
        let mut recorder = Schematic::of(call.host).recorder.borrow_mut();
        for intent in stated {
            recorder.given[intent.given].taken = true;
            recorder.intents.push(Intent {
                word: intent.word,
                place: intent.place.clone(),
                intent: intent.intent.clone(),
            });
        }
        recorder.intents_place = Some(call.place);
        Ok(NoneType)
    }

    /// An input signal.
    fn inp<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        port_word(&INP, name, kwargs, eval)
    }

    /// An output signal.
    fn out<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        port_word(&OUT, name, kwargs, eval)
    }

    /// An inout signal.
    fn inout<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        port_word(&INOUT, name, kwargs, eval)
    }

    /// An inout supply.
    fn supply<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        port_word(&SUPPLY, name, kwargs, eval)
    }

    /// An inout ground.
    fn ground<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        port_word(&GROUND, name, kwargs, eval)
    }

    /// An input bias.
    fn bias<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        port_word(&BIAS, name, kwargs, eval)
    }

    /// An input clock, with its complement.
    fn clock<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        port_word(&CLOCK, name, kwargs, eval)
    }

    /// An NMOS of the class `class`.
    fn nmos<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] class: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        device_word(&NMOS, name, class, kwargs, eval)
    }

    /// A PMOS of the class `class`.
    fn pmos<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] class: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        device_word(&PMOS, name, class, kwargs, eval)
    }

    /// A resistor of the class `class`.
    fn resistor<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] class: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        device_word(&RESISTOR, name, class, kwargs, eval)
    }

    /// A capacitor of the class `class`.
    fn capacitor<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] class: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        device_word(&CAPACITOR, name, class, kwargs, eval)
    }

    /// A diode of the class `class`.
    fn diode<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] class: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        device_word(&DIODE, name, class, kwargs, eval)
    }

    /// The size of a dummy switch `ratio` as wide as a switch of the size
    /// `size`, a `ledare.MosfetSize` of `p()`, which a MOSFET's `size`
    /// takes: what the vocabulary's `dummy_switch_size` computes.
    fn dummy_switch_size<'v>(
        #[starlark(require = pos)] size: Value<'v>,
        #[starlark(require = pos)] ratio: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, DUMMY_SWITCH_SIZE.word, kwargs)?;
        let switch = mosfet_size(&call, size, "a switch's, a `ledare.MosfetSize` of `p()`")?;
        let ratio = ratio_of(&call, ratio)?;
        let size = schematic_words::dummy_switch_size(switch, ratio)
            .map_err(|refused| call.fail(refused.to_string()))?;
        Ok(eval.heap().alloc(DummySizeValue(size)))
    }

    /// An instance of `child`, each of its ports on a net.
    fn instance<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] child: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let call = Call::new(eval);
        let name = new_part_name(&call, name)?;
        let Some(child) = ChildValue::from_value(child) else {
            return Err(call.fail(format!(
                "`instance` places a child, `child(\"...\")`, not {}",
                described(child)
            )));
        };
        let keywords = Keywords::new(kwargs);
        let ports: Vec<&str> = child.ports.iter().map(|port| port.name.as_str()).collect();
        if let Some(unknown) = keywords.unknown(&ports) {
            return Err(call.fail(format!(
                "the child `{}` has no port `{unknown}`: its ports are {}",
                child.field,
                listed(&ports)
            )));
        }
        let mut connections = Vec::new();
        for port in &ports {
            let Some(value) = keywords.get(port) else {
                return Err(call.fail(format!(
                    "the port `{port}` of the child `{}` is left out: each port of a child is \
                     on a net, or `no_connect()`",
                    child.field
                )));
            };
            connections.push(connection(&call, &name, port, value)?);
        }
        let instance = schematic_words::instance(&child.field, connections);
        Schematic::of(call.host)
            .recorder
            .borrow_mut()
            .parts
            .push(Part {
                name: name.into(),
                place: call.place,
                body: Body::Instance(instance),
            });
        Ok(NoneType)
    }

    /// A connection left open, on a net of its own: `name`, or its part's and
    /// its connection's.
    fn no_connect<'v>(
        #[starlark(require = pos)] name: Option<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "no_connect", kwargs)?;
        let name = match name.filter(|name| !name.is_none()) {
            None => None,
            Some(name) => {
                let name = str_of(&call, "name", name, "a net's name, a str")?;
                Some(net_name(&call, name)?)
            }
        };
        Ok(eval.heap().alloc(NoConnectValue { name }))
    }
}

/// The str of the keyword `keyword` of a call of `word`, which it takes and
/// which is `wanted`.
fn required_str(
    call: &Call,
    word: &str,
    keywords: &Keywords,
    keyword: &str,
    wanted: &str,
) -> starlark::Result<String> {
    let Some(value) = keywords.get(keyword) else {
        return Err(call.fail(format!("`{word}` takes `{keyword} = `, which is left out")));
    };
    Ok(str_of(call, keyword, value, wanted)?.to_string())
}

/// The intent of a net's classification, `word(net)`.
fn net_word<'v>(
    word: NetWord,
    net: Value<'v>,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let call = Call::new(eval);
    let table = word.word();
    no_keywords(&call, table.word, kwargs)?;
    let net = named(&call, "`net`", net, Kind::Net)?;
    intent_value(call, table.word, word.intent(net), eval)
}

/// The intent of a pair of parts, `word(a, b)`.
fn pair_word<'v>(
    word: PairWord,
    a: Value<'v>,
    b: Value<'v>,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let call = Call::new(eval);
    let table = word.word();
    no_keywords(&call, table.word, kwargs)?;
    let a = named(&call, "`a`", a, Kind::Part)?;
    let b = named(&call, "`b`", b, Kind::Part)?;
    intent_value(call, table.word, word.intent(a, b), eval)
}

/// A dummy switch's ratio, `ratio`: an int `n`, `n / 1`, or a pair of ints,
/// `(n, d)` or `[n, d]`, `n / d`, as given, whose denominator isn't 0; never
/// a float, which can't hold a third.
fn ratio_of(call: &Call, value: Value) -> starlark::Result<Ratio> {
    const WANTED: &str =
        "a ratio is an int, or a pair of ints, its numerator and its denominator, as `(1, 2)`";
    let (numerator, denominator) = if value.get_type() == "int" {
        (int_of(call, "ratio", value, 64, WANTED)?, 1)
    } else {
        let items = TupleRef::from_value(value)
            .map(|tuple| tuple.content().to_vec())
            .or_else(|| ListRef::from_value(value).map(|list| list.content().to_vec()));
        let Some(items) = items else {
            return Err(call.fail(format!("`ratio` is {}: {WANTED}", described(value))));
        };
        let [numerator, denominator] = items[..] else {
            return Err(call.fail(format!("`ratio` is {}: {WANTED}", value.to_repr())));
        };
        for item in [numerator, denominator] {
            if item.get_type() != "int" {
                return Err(call.fail(format!("`ratio` holds {}: {WANTED}", described(item))));
            }
        }
        (
            int_of(call, "ratio", numerator, 64, WANTED)?,
            int_of(call, "ratio", denominator, 64, WANTED)?,
        )
    };
    Ratio::new(numerator, denominator).ok_or_else(|| {
        call.fail(format!(
            "`ratio` is {}, whose denominator is 0",
            value.to_repr()
        ))
    })
}

/// The intent of one property of a matched group, `word(members)`: the
/// group property's word of the vocabulary that the host's function of
/// that name states.
fn group_word<'v>(
    word: &'static str,
    members: Value<'v>,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let call = Call::new(eval);
    no_keywords(&call, word, kwargs)?;
    let members = all_named(&call, "`members`", members, Kind::Part)?;
    // The words' test holds each of the host's to the vocabulary's.
    let Some(group) = GroupWord::named(word) else {
        return Err(call.fail(format!(
            "`{word}` is no group property's word of the vocabulary, schematic_words"
        )));
    };
    intent_value(call, group.word, group.intent(members), eval)
}

/// The words of the properties of a matched group, one for each of the
/// vocabulary's (`schematic_words::GROUP_WORDS`), by its word, in its
/// order. A preset's `without` and `electrical` name them so too.
macro_rules! group_words {
    ($($word:ident),* $(,)?) => {
        /// The group properties' words: each gives an intent over a list of
        /// parts' names, which `intents` takes.
        #[starlark_module]
        fn group_words(builder: &mut GlobalsBuilder) {
            $(
                fn $word<'v>(
                    #[starlark(require = pos)] members: Value<'v>,
                    #[starlark(kwargs)] kwargs: DictRef<'v>,
                    eval: &mut Evaluator<'v, '_, '_>,
                ) -> starlark::Result<Value<'v>> {
                    group_word(stringify!($word), members, kwargs, eval)
                }
            )*
        }
    };
}

group_words!(
    unit_devices,
    gate_direction,
    proximity,
    same_well,
    same_contact_positions,
    current_direction,
    interdigitation,
    end_dummies,
    equal_diffusion_lengths,
    equal_metal_coverage,
    no_mim_above,
    non_minimum_size,
    equal_wiring,
    common_centroid,
    equal_second_moments,
    compact_placement,
    equal_well_edges,
    no_unrelated_conductors,
    wiring_drop_match,
    equal_coupling_per_unit,
);

/// Keywords accepted by the outline symbol words (`box`, `triangle`,
/// `trapezoid`).
const OUTLINE_KEYWORDS: &[&str] = &[
    "left", "right", "top", "bottom", "size", "names", "label", "art",
];

/// Keywords accepted by `drawn(...)`.
const DRAWN_KEYWORDS: &[&str] = &["box", "pins", "art"];

/// A signed 32-bit integer tuple pair `(x, y)`.
///
/// `verb` is `"is"` when `value` is the keyword argument itself (`size`,
/// `at`) and `"holds"` when `value` is an element of it (a corner of
/// `drawn`'s `box`).
fn grid_point(
    call: &Call,
    keyword: &str,
    verb: &str,
    value: Value,
    wanted: &str,
) -> starlark::Result<(i32, i32)> {
    let Some(tuple) = TupleRef::from_value(value) else {
        return Err(call.fail(format!("`{keyword}` {verb} {}: {wanted}", described(value))));
    };
    let &[x, y] = tuple.content() else {
        return Err(call.fail(format!("`{keyword}` {verb} {}: {wanted}", value.to_repr())));
    };
    for coord in [x, y] {
        if coord.get_type() != "int" {
            return Err(call.fail(format!("`{keyword}` holds {}: {wanted}", described(coord))));
        }
    }
    Ok((
        int_of(call, keyword, x, 32, wanted)? as i32,
        int_of(call, keyword, y, 32, wanted)? as i32,
    ))
}

/// An outline side's slot list: a list of ports or `None`.
fn outline_slots(call: &Call, side: &str, value: Value) -> starlark::Result<Vec<Option<String>>> {
    const WANTED: &str = "a list of ports or None";
    let Some(list) = ListRef::from_value(value) else {
        return Err(call.fail(format!("`{side}` is {}: {WANTED}", described(value))));
    };
    let mut slots = Vec::with_capacity(list.content().len());
    for item in list.content() {
        if item.is_none() {
            slots.push(None);
        } else {
            let what = format!("`{side}`");
            slots.push(Some(named(call, &what, *item, Kind::OwnPort)?));
        }
    }
    Ok(slots)
}

/// An outline's `names` dict: port to display text.
fn outline_names(call: &Call, value: Value) -> starlark::Result<BTreeMap<String, String>> {
    const WANTED: &str = "a dict from port to display text";
    let Some(dict) = DictRef::from_value(value) else {
        return Err(call.fail(format!("`names` is {}: {WANTED}", described(value))));
    };
    let mut names = BTreeMap::new();
    for (key, val) in dict.iter() {
        let port = named(call, "a key of `names`", key, Kind::OwnPort)?;
        let Some(display) = val.unpack_str() else {
            return Err(call.fail(format!(
                "`names` maps `{port}` to {}: {WANTED}",
                described(val)
            )));
        };
        names.insert(port, display.to_string());
    }
    Ok(names)
}

/// An outline symbol (`box`, `triangle` or `trapezoid`), which `symbol(...)`
/// takes.
fn outline_word<'v>(
    kind: sg::OutlineKind,
    word: &'static str,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let call = Call::new(eval);
    let keywords = Keywords::new(kwargs);
    known_keywords(&call, word, &keywords, OUTLINE_KEYWORDS)?;
    let left = match keywords.given("left") {
        None => Vec::new(),
        Some(value) => outline_slots(&call, "left", value)?,
    };
    let right = match keywords.given("right") {
        None => Vec::new(),
        Some(value) => outline_slots(&call, "right", value)?,
    };
    let top = match keywords.given("top") {
        None => Vec::new(),
        Some(value) => outline_slots(&call, "top", value)?,
    };
    let bottom = match keywords.given("bottom") {
        None => Vec::new(),
        Some(value) => outline_slots(&call, "bottom", value)?,
    };
    let size = match keywords.given("size") {
        None => None,
        Some(value) => Some(grid_point(
            &call,
            "size",
            "is",
            value,
            "an integer pair `(w, h)`",
        )?),
    };
    let names = match keywords.given("names") {
        None => BTreeMap::new(),
        Some(value) => outline_names(&call, value)?,
    };
    let label = match keywords.given("label") {
        None => None,
        Some(value) => Some(str_of(&call, "label", value, "an interior label, a str")?.to_string()),
    };
    let art = match keywords.given("art") {
        None => None,
        Some(value) => Some(str_of(&call, "art", value, "SVG artwork, a str")?.to_string()),
    };
    let spec = SymbolSpec::Outline(sg::OutlineSpec {
        kind,
        left,
        right,
        top,
        bottom,
        size,
        names,
        label,
        art,
    });
    let given = Schematic::of(call.host)
        .recorder
        .borrow_mut()
        .give(Gave::Symbol(word), &call.place);
    Ok(eval.heap().alloc(SymbolValue { word, spec, given }))
}

/// The block symbol words: `symbol`, `box`, `triangle`, `trapezoid`, `drawn`
/// and `symbol_pin` (proposals/done/schematic_geometry.md, Step 5A).
#[starlark_module]
fn symbol_words(builder: &mut GlobalsBuilder) {
    /// The block's symbol, for parents and testbenches; called at most once.
    fn symbol<'v>(
        #[starlark(require = pos)] spec: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let call = Call::new(eval);
        no_keywords(&call, "symbol", kwargs)?;
        let first = Schematic::of(call.host)
            .recorder
            .borrow()
            .symbol
            .as_ref()
            .map(|declared| call.line(&declared.place));
        if let Some(line) = first {
            return Err(call.fail(format!(
                "`symbol` is called once at most, and was at line {line}"
            )));
        }
        let Some(sym) = SymbolValue::from_value(spec) else {
            return Err(call.fail(format!(
                "`symbol` is {}: a symbol, as `box(...)`, `triangle(...)`, `trapezoid(...)` or \
                 `drawn(...)` gives one",
                described(spec)
            )));
        };
        let mut recorder = Schematic::of(call.host).recorder.borrow_mut();
        recorder.given[sym.given].taken = true;
        recorder.symbol = Some(DeclaredSymbol {
            spec: sym.spec.clone(),
            place: call.place,
        });
        Ok(NoneType)
    }

    /// A rectangular block symbol outline.
    fn r#box<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        outline_word(sg::OutlineKind::Box, "box", kwargs, eval)
    }

    /// A triangular block symbol outline (flat left, apex right).
    fn triangle<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        outline_word(sg::OutlineKind::Triangle, "triangle", kwargs, eval)
    }

    /// A trapezoidal block symbol outline (long left, short right).
    fn trapezoid<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        outline_word(sg::OutlineKind::Trapezoid, "trapezoid", kwargs, eval)
    }

    /// A pin of a `drawn(...)` symbol: its grid coordinate and outward
    /// direction.
    fn symbol_pin<'v>(
        #[starlark(require = pos)] at: Value<'v>,
        #[starlark(require = pos)] direction: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "symbol_pin", kwargs)?;
        let (x, y) = grid_point(&call, "at", "is", at, "an integer pair `(x, y)`")?;
        const DIRECTIONS: &str = "a direction is \"left\", \"right\", \"up\" or \"down\"";
        let direction = match direction.unpack_str() {
            Some(named) if sg::Direction::parse(named).is_some() => named.to_string(),
            Some(_) => {
                return Err(call.fail(format!(
                    "`direction` is {}: {DIRECTIONS}",
                    direction.to_repr()
                )));
            }
            None => {
                return Err(call.fail(format!(
                    "`direction` is {}: {DIRECTIONS}",
                    described(direction)
                )));
            }
        };
        let given = Schematic::of(call.host)
            .recorder
            .borrow_mut()
            .give(Gave::Pin, &call.place);
        Ok(eval.heap().alloc(PinValue {
            at: sg::GridPoint::new(x, y),
            direction,
            given,
        }))
    }

    /// A custom block symbol with explicit box, pins and SVG subset artwork.
    fn drawn<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "drawn", &keywords, DRAWN_KEYWORDS)?;
        let Some(box_val) = keywords.get("box") else {
            return Err(call.fail("`drawn` takes `box = `, which is left out"));
        };
        const BOX_WANTED: &str = "a pair of integer corners, `((x1, y1), (x2, y2))`";
        let Some(corners) = TupleRef::from_value(box_val) else {
            return Err(call.fail(format!("`box` is {}: {BOX_WANTED}", described(box_val))));
        };
        let &[min_val, max_val] = corners.content() else {
            return Err(call.fail(format!("`box` is {}: {BOX_WANTED}", box_val.to_repr())));
        };
        let (x1, y1) = grid_point(&call, "box", "holds", min_val, BOX_WANTED)?;
        let (x2, y2) = grid_point(&call, "box", "holds", max_val, BOX_WANTED)?;

        let Some(pins_val) = keywords.get("pins") else {
            return Err(call.fail("`drawn` takes `pins = `, which is left out"));
        };
        const PINS_WANTED: &str = "a dict from port to `symbol_pin((x, y), direction)`";
        let Some(dict) = DictRef::from_value(pins_val) else {
            return Err(call.fail(format!("`pins` is {}: {PINS_WANTED}", described(pins_val))));
        };
        let mut pins = Vec::with_capacity(dict.len());
        let mut taken_pins = Vec::with_capacity(dict.len());
        for (key, val) in dict.iter() {
            let name = named(&call, "a key of `pins`", key, Kind::OwnPort)?;
            let Some(pin_val) = PinValue::from_value(val) else {
                return Err(call.fail(format!(
                    "`pins` maps `{name}` to {}: {PINS_WANTED}",
                    described(val)
                )));
            };
            pins.push(sg::SymbolPinSpec::new(
                name,
                pin_val.at,
                pin_val.direction.clone(),
            ));
            taken_pins.push(pin_val.given);
        }

        let Some(art_val) = keywords.get("art") else {
            return Err(call.fail("`drawn` takes `art = `, which is left out"));
        };
        let art = str_of(&call, "art", art_val, "SVG artwork, a str")?.to_string();

        let mut recorder = Schematic::of(call.host).recorder.borrow_mut();
        for pin_given in taken_pins {
            recorder.given[pin_given].taken = true;
        }
        let given = recorder.give(Gave::Symbol("drawn"), &call.place);
        Ok(eval.heap().alloc(SymbolValue {
            word: "drawn",
            spec: SymbolSpec::Drawn {
                box_min: sg::GridPoint::new(x1, y1),
                box_max: sg::GridPoint::new(x2, y2),
                pins,
                art,
            },
            given,
        }))
    }
}

/// The words of the kinds of reference that a schematic takes.
#[starlark_module]
fn reference_words(builder: &mut GlobalsBuilder) {
    /// One connection of the module.
    fn net<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        reference_word(eval, Kind::Net, Reach::Local, name, kwargs)
    }

    /// A terminal of a device, `term("M1.d")`.
    fn term<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        reference_word(eval, Kind::Terminal, Reach::Local, name, kwargs)
    }

    /// No word of the host's: refused with those that a connection is called
    /// by.
    fn pin<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] direction: Option<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let _ = kwargs;
        let call = Call::new(eval);
        if direction.is_some() {
            return Err(call.fail("a drawn symbol's pin is `symbol_pin((x, y), \"left\")`"));
        }
        Err(pin_refused(&call, name))
    }

    /// A device or an instance of a child.
    fn part<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        reference_word(eval, Kind::Part, Reach::Local, name, kwargs)
    }

    /// A port of the module, which `inp("a")` and the like declare.
    fn port<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        reference_word(eval, Kind::OwnPort, Reach::Local, name, kwargs)
    }
}

/// Every word of the host's: its own, the references', the ports', the
/// devices', the symbols', the intents' and the group properties'.
pub(crate) fn host_words(builder: &mut GlobalsBuilder) {
    reference_words(builder);
    words(builder);
    symbol_words(builder);
    intent_words(builder);
    group_words(builder);
}

/// The intents' words but the group properties': each gives an intent,
/// which `intents` takes.
#[starlark_module]
fn intent_words(builder: &mut GlobalsBuilder) {
    /// The precise matching preset over `members`.
    fn precise_match<'v>(
        #[starlark(require = pos)] members: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        preset_word(PresetWord::PreciseMatch, members, kwargs, eval)
    }

    /// The moderate matching preset over `members`.
    fn moderate_match<'v>(
        #[starlark(require = pos)] members: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        preset_word(PresetWord::ModerateMatch, members, kwargs, eval)
    }

    /// The minimal matching preset over `members`.
    fn minimal_match<'v>(
        #[starlark(require = pos)] members: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        preset_word(PresetWord::MinimalMatch, members, kwargs, eval)
    }

    /// Two parts related by a symmetry of the circuit.
    fn symmetric<'v>(
        #[starlark(require = pos)] a: Value<'v>,
        #[starlark(require = pos)] b: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        pair_word(PairWord::Symmetric, a, b, kwargs, eval)
    }

    /// Two alike parts that the layout mirrors, in a circuit without that
    /// symmetry.
    fn mirrored<'v>(
        #[starlark(require = pos)] a: Value<'v>,
        #[starlark(require = pos)] b: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        pair_word(PairWord::Mirrored, a, b, kwargs, eval)
    }

    /// Two source-coupled MOSFETs that form a differential pair, without
    /// requiring identical sizes or mirror symmetry.
    fn differential_pair<'v>(
        #[starlark(require = pos)] a: Value<'v>,
        #[starlark(require = pos)] b: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        pair_word(PairWord::DifferentialPair, a, b, kwargs, eval)
    }

    /// A net that is a victim of capacitive coupling.
    fn sensitive<'v>(
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        net_word(NetWord::Sensitive, net, kwargs, eval)
    }

    /// A net that swings and can disturb a sensitive one.
    fn aggressor<'v>(
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        net_word(NetWord::Aggressor, net, kwargs, eval)
    }

    /// A net whose edges the block's use needs fast.
    fn speed_critical<'v>(
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        net_word(NetWord::SpeedCritical, net, kwargs, eval)
    }

    /// A net whose cuts' resistance the block's use needs to vary little.
    fn resistance_critical<'v>(
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        net_word(NetWord::ResistanceCritical, net, kwargs, eval)
    }

    /// A MOSFET's junction with its body, at its drain or its source, that
    /// the circuit may forward-bias, and why.
    fn forward_biased<'v>(
        #[starlark(require = pos)] junction: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        let word = FORWARD_BIASED.word;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, word, &keywords, &names(FORWARD_BIASED.keywords))?;
        let junction = named(&call, "`junction`", junction, Kind::Terminal)?;
        let ConnectionForm {
            part,
            name: terminal,
        } = ConnectionForm::split(&junction).expect("a terminal's form is held");
        let why = required_str(&call, word, &keywords, "why", "a reason, a str")?;
        let intent = schematic_words::forward_biased(part.to_string(), terminal.to_string(), why);
        intent_value(call, word, intent, eval)
    }

    /// A dummy switch of a clocked switch, on one of its nodes, `ratio` as
    /// wide as it.
    fn dummy_switch<'v>(
        #[starlark(require = pos)] dummy: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        let word = DUMMY_SWITCH.word;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, word, &keywords, &names(DUMMY_SWITCH.keywords))?;
        let dummy = named(&call, "`dummy`", dummy, Kind::Part)?;
        let switch = required_named(&call, word, &keywords, "switch", Kind::Part)?;
        let node = required_named(&call, word, &keywords, "node", Kind::Net)?;
        let Some(given) = keywords.get("ratio") else {
            return Err(call.fail(format!("`{word}` takes `ratio = `, which is left out")));
        };
        let ratio = ratio_of(&call, given)?;
        let intent = schematic_words::dummy_switch(dummy, switch, node, ratio);
        intent_value(call, word, intent, eval)
    }

    /// The parasitics of the module's mirror images held equal.
    fn parasitic_symmetry<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        let word = PARASITIC_SYMMETRY.word;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, word, &keywords, &names(PARASITIC_SYMMETRY.keywords))?;
        let nets = match keywords.get("nets") {
            None => None,
            Some(nets) => Some(all_named(&call, "`nets`", nets, Kind::Net)?),
        };
        let capacitance = match keywords.get("capacitance") {
            None => None,
            Some(value) => Some(bool_of(&call, "capacitance", value)?),
        };
        let resistance = match keywords.get("resistance") {
            None => None,
            Some(value) => Some(bool_of(&call, "resistance", value)?),
        };
        const PAIRS: &str = "a list of pairs of nets, each a tuple or a list of two";
        let exclude_capacitances = match keywords.get("exclude_capacitances") {
            None => None,
            Some(value) => {
                let Some(list) = ListRef::from_value(value) else {
                    return Err(call.fail(format!(
                        "`exclude_capacitances` is {}: {PAIRS}",
                        described(value)
                    )));
                };
                let mut pairs = Vec::new();
                for item in list.content() {
                    let pair = TupleRef::from_value(*item)
                        .map(|tuple| tuple.content().to_vec())
                        .or_else(|| ListRef::from_value(*item).map(|list| list.content().to_vec()));
                    let Some([a, b]) = pair.as_deref() else {
                        let what = match pair {
                            Some(_) => item.to_repr(),
                            None => described(*item),
                        };
                        return Err(
                            call.fail(format!("`exclude_capacitances` holds {what}: {PAIRS}"))
                        );
                    };
                    let net = |net: &Value| {
                        named(&call, "a pair of `exclude_capacitances`", *net, Kind::Net)
                    };
                    pairs.push((net(a)?, net(b)?));
                }
                Some(pairs)
            }
        };
        let intent = schematic_words::parasitic_symmetry(
            nets,
            capacitance,
            resistance,
            exclude_capacitances,
        );
        intent_value(call, word, intent, eval)
    }

    /// A MOSFET whose parameters its use ages.
    fn aging_critical<'v>(
        #[starlark(require = pos)] device: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        let word = AGING_CRITICAL.word;
        no_keywords(&call, word, kwargs)?;
        let device = named(&call, "`device`", device, Kind::Part)?;
        let intent = schematic_words::aging_critical(device);
        intent_value(call, word, intent, eval)
    }
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
