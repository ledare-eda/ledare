//! The host's words, as `#[starlark_module]` functions
//! (proposals/done/procedural_schematics.md, "The words"). A word takes what it
//! takes by position by position alone and the rest by keyword alone, as its
//! `**kwargs`, which every word takes, one that takes no keyword too; and
//! each argument as a `Value` whose type it checks itself. So every refusal
//! of an argument, an unknown keyword's included, is in the host's words,
//! and the crate words a call's arity alone.

use std::collections::BTreeMap;

use circuit_rust_proto::ledare::{Port, port};
use declarations_rust_proto::ledare::procedural as proto;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::none::NoneType;
use starlark::values::tuple::TupleRef;
use starlark::values::{UnpackValue, Value};

use crate::host::Host;
use crate::place::{Place, line_and_column};
use crate::reading::Reading;
use crate::recorder::{Body, DeclaredPort, Gave, Intent, Part};
use crate::values::{
    ChildValue, IntentValue, MessageValue, NoConnectValue, PortValue, QuantityValue,
};

/// A word's call: the host, and where the call stands.
struct Call<'h, 'e> {
    host: &'h Host<'e>,
    place: Place,
}

impl<'h, 'e> Call<'h, 'e> {
    fn new(eval: &Evaluator<'_, 'h, 'e>) -> Call<'h, 'e> {
        Call {
            host: Host::of(eval),
            place: Place::of_call(&eval.call_stack()),
        }
    }

    /// Fails the call with `message`.
    fn fail(&self, message: impl Into<String>) -> starlark::Error {
        self.host.fail(&self.place, message)
    }

    /// The line, from 1, of `place`.
    fn line(&self, place: &Place) -> u32 {
        line_and_column(self.host.inputs.text(), place.call.start).0
    }
}

/// `items` as a reader reads a list of them: "`a`", "`a` and `b`", "`a`,
/// `b` and `c`".
fn listed<S: AsRef<str>>(items: &[S]) -> String {
    let quoted: Vec<String> = items
        .iter()
        .map(|item| format!("`{}`", item.as_ref()))
        .collect();
    match quoted.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// `value` as an error names it: None, or its type with its article, `a
/// str`, `an int`.
fn described(value: Value) -> String {
    if value.is_none() {
        return "None".to_string();
    }
    let kind = match value.get_type() {
        "string" => "str",
        other => other,
    };
    let article = if kind.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    format!("{article} {kind}")
}

/// Whether `name` is a part's or a port's name: a letter or `_`, then
/// letters, digits and `_` (`_NAME` in ledare/schematic/schematic.py).
fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether `name` is a net's name: a letter or `_`, then letters, digits,
/// `_`, `.`, `[` and `]` (`_NET` in ledare/circuit/validate.py).
fn is_net(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '[' | ']'))
}

const NAME_FORM: &str = "a letter or `_`, then letters, digits and `_`";
const NET_FORM: &str = "a letter or `_`, then letters, digits, `_`, `.`, `[` and `]`";

/// `value`, the argument `argument`, as a str, or the call's failure that
/// says it is `wanted`.
fn str_of<'v>(
    call: &Call,
    argument: &str,
    value: Value<'v>,
    wanted: &str,
) -> starlark::Result<&'v str> {
    value
        .unpack_str()
        .ok_or_else(|| call.fail(format!("`{argument}` is {}: {wanted}", described(value))))
}

/// A part's name, `argument`, of its form.
fn part_name(call: &Call, value: Value) -> starlark::Result<String> {
    let name = str_of(call, "name", value, "a part's name, a str")?;
    if !is_name(name) {
        return Err(call.fail(format!("`{name}` is no part's name: {NAME_FORM}")));
    }
    Ok(name.to_string())
}

/// A part's name, unless the module has a part of that name already.
fn new_part_name(call: &Call, value: Value) -> starlark::Result<String> {
    let name = part_name(call, value)?;
    let first = call
        .host
        .recorder
        .borrow()
        .part(&name)
        .map(|part| call.line(&part.place));
    if let Some(line) = first {
        return Err(call.fail(format!(
            "the part `{name}` is stated twice, first at line {line}"
        )));
    }
    Ok(name)
}

/// A port's name, of its form; `argument` names it in an error.
fn port_name(call: &Call, argument: &str, value: Value) -> starlark::Result<String> {
    let name = str_of(call, argument, value, "a port's name, a str")?;
    if !is_name(name) {
        return Err(call.fail(format!("`{name}` is no port's name: {NAME_FORM}")));
    }
    Ok(name.to_string())
}

/// A net's name, of its form.
fn net_name(call: &Call, name: &str) -> starlark::Result<String> {
    if !is_net(name) {
        return Err(call.fail(format!("`{name}` is no net's name: {NET_FORM}")));
    }
    Ok(name.to_string())
}

/// A bool, the keyword `keyword`.
fn bool_of(call: &Call, keyword: &str, value: Value) -> starlark::Result<bool> {
    value.unpack_bool().ok_or_else(|| {
        call.fail(format!(
            "`{keyword}` is {}: True or False",
            described(value)
        ))
    })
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

/// A list of strs, the argument `argument`, which is `wanted`.
fn strs(call: &Call, argument: &str, value: Value, wanted: &str) -> starlark::Result<Vec<String>> {
    let Some(list) = ListRef::from_value(value) else {
        return Err(call.fail(format!("`{argument}` is {}: {wanted}", described(value))));
    };
    list.content()
        .iter()
        .map(|item| {
            item.unpack_str().map(str::to_string).ok_or_else(|| {
                call.fail(format!("`{argument}` holds {}: {wanted}", described(*item)))
            })
        })
        .collect()
}

/// A call's keywords, in the order of the call.
struct Keywords<'v> {
    given: Vec<(String, Value<'v>)>,
}

impl<'v> Keywords<'v> {
    fn new(kwargs: DictRef<'v>) -> Keywords<'v> {
        Keywords {
            given: kwargs
                .iter()
                .map(|(key, value)| (key.unpack_str().unwrap_or_default().to_string(), value))
                .collect(),
        }
    }

    /// The first keyword that isn't `known`.
    fn unknown(&self, known: &[&str]) -> Option<&str> {
        self.given
            .iter()
            .map(|(key, _)| key.as_str())
            .find(|key| !known.contains(key))
    }

    /// The value of `keyword`, if the call gives it.
    fn get(&self, keyword: &str) -> Option<Value<'v>> {
        self.given
            .iter()
            .find(|(key, _)| key == keyword)
            .map(|(_, value)| *value)
    }

    /// The value of `keyword`, unless it is absent or None.
    fn given(&self, keyword: &str) -> Option<Value<'v>> {
        self.get(keyword).filter(|value| !value.is_none())
    }
}

/// Refuses the keywords of a call of `word`, which takes none.
fn no_keywords(call: &Call, word: &str, kwargs: DictRef) -> starlark::Result<()> {
    match Keywords::new(kwargs).unknown(&[]) {
        Some(unknown) => Err(call.fail(format!(
            "`{word}` takes no `{unknown}`: it takes no keywords"
        ))),
        None => Ok(()),
    }
}

/// The pin `pin` of the part `part`, on `value`: a net's name, or
/// `no_connect()`'s value, which puts it on a net of its own, the name that
/// it gives or `<part>.<pin>`.
fn pin(call: &Call, part: &str, pin: &str, value: Value) -> starlark::Result<proto::Pin> {
    let (net, open) = if let Some(open) = NoConnectValue::from_value(value) {
        let net = open.name.clone().unwrap_or_else(|| format!("{part}.{pin}"));
        (net, true)
    } else if let Some(net) = value.unpack_str() {
        (net_name(call, net)?, false)
    } else {
        return Err(call.fail(format!(
            "`{pin}` is {}: a pin is a net's name, or `no_connect()` for one left open",
            described(value)
        )));
    };
    Ok(proto::Pin {
        pin: pin.to_string(),
        net,
        open,
        ..Default::default()
    })
}

/// A port's word: its direction, its role, and whether it takes a clock's
/// complement.
struct PortWord {
    word: &'static str,
    direction: port::Direction,
    role: port::Role,
    clock: bool,
}

/// The port that `word` gives, named `name`, with the keywords `kwargs`.
fn port_word<'v>(
    word: PortWord,
    name: Value<'v>,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let call = Call::new(eval);
    let name = port_name(&call, "name", name)?;
    let keywords = Keywords::new(kwargs);
    let known: &[&str] = if word.clock {
        &["edge", "complement", "no_connect"]
    } else {
        &["edge", "no_connect"]
    };
    if let Some(unknown) = keywords.unknown(known) {
        return Err(call.fail(format!(
            "`{}` takes no `{unknown}`: its keywords are {}",
            word.word,
            listed(known)
        )));
    }
    let edge = match keywords.given("edge") {
        None => port::Edge::EDGE_UNSPECIFIED,
        Some(edge) => {
            const EDGES: &str = "an edge is None, \"top\", \"bottom\", \"left\" or \"right\"";
            match edge.unpack_str() {
                Some("top") => port::Edge::TOP,
                Some("bottom") => port::Edge::BOTTOM,
                Some("left") => port::Edge::LEFT,
                Some("right") => port::Edge::RIGHT,
                Some(_) => return Err(call.fail(format!("`edge` is {}: {EDGES}", edge.to_repr()))),
                None => return Err(call.fail(format!("`edge` is {}: {EDGES}", described(edge)))),
            }
        }
    };
    let complement = match keywords.given("complement") {
        None => String::new(),
        Some(complement) => {
            if complement.unpack_str().is_none() {
                return Err(call.fail(format!(
                    "`complement` is {}: None or a port's name",
                    described(complement)
                )));
            }
            port_name(&call, "complement", complement)?
        }
    };
    let no_connect = match keywords.get("no_connect") {
        None => false,
        Some(value) => bool_of(&call, "no_connect", value)?,
    };
    let given = call
        .host
        .recorder
        .borrow_mut()
        .give(Gave::Port(name.clone()), &call.place);
    let port = Port {
        name,
        direction: word.direction.into(),
        role: word.role.into(),
        edge: edge.into(),
        complement,
        ..Default::default()
    };
    Ok(eval.heap().alloc(PortValue {
        port,
        no_connect,
        place: call.place,
        given,
    }))
}

/// A device's word: its kind, its pins and its sizes, in their order.
struct DeviceWord {
    word: &'static str,
    kind: proto::device::Kind,
    pins: &'static [&'static str],
    sizes: &'static [&'static str],
}

const MOSFET_PINS: &[&str] = &["d", "g", "s", "b"];
const MOSFET_SIZES: &[&str] = &["w", "l", "fingers", "multiplier"];

/// What a size is, where it is of another type.
fn wanted(size: &str) -> (&'static str, u32) {
    match size {
        "w" | "l" => ("a size is an int of nm, as `p()` reads a length", 64),
        _ => ("a count is an int", 32),
    }
}

/// Records the device that `word` states, named `name`, of the class
/// `class`, with its pins and sizes by keyword.
fn device_word<'v>(
    word: DeviceWord,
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
    let mosfet = word.sizes == MOSFET_SIZES;
    let mut known: Vec<&str> = word.pins.iter().chain(word.sizes).copied().collect();
    if mosfet {
        known.push("size");
    }
    if let Some(unknown) = keywords.unknown(&known) {
        return Err(call.fail(format!(
            "`{}` takes no `{unknown}`: its pins are {}, and its size {}{}",
            word.word,
            listed(word.pins),
            listed(word.sizes),
            if mosfet { ", or `size`" } else { "" }
        )));
    }
    let mut pins = Vec::new();
    for pin_name in word.pins {
        let Some(value) = keywords.get(pin_name) else {
            return Err(call.fail(format!(
                "`{}` takes `{pin_name} = `, which is left out",
                word.word
            )));
        };
        pins.push(pin(&call, &name, pin_name, value)?);
    }
    let mut sizes: BTreeMap<&str, i64> = BTreeMap::new();
    if let Some(size) = keywords.get("size") {
        if let Some(given) = MOSFET_SIZES.iter().find(|s| keywords.get(s).is_some()) {
            return Err(call.fail(format!(
                "`size` is in place of {}, and the call gives `{given}` too",
                listed(MOSFET_SIZES)
            )));
        }
        let message = MessageValue::from_value(size)
            .filter(|message| message.0.full_name == "ledare.MosfetSize");
        let Some(message) = message else {
            let what = match MessageValue::from_value(size) {
                Some(other) => format!("a `{}`", other.0.full_name),
                None => described(size),
            };
            return Err(call.fail(format!("`size` is {what}: a `ledare.MosfetSize` of `p()`")));
        };
        for size_name in MOSFET_SIZES {
            match message.0.fields.get(*size_name) {
                Some(Reading::Int(value)) => {
                    sizes.insert(size_name, *value);
                }
                _ => {
                    return Err(call.fail(format!("`size.{size_name}` is unset")));
                }
            }
        }
    } else {
        for size_name in word.sizes {
            let default = match *size_name {
                "fingers" | "multiplier" => Some(1),
                _ => None,
            };
            let value = match keywords.get(size_name) {
                None if *size_name == "w" && word.kind == proto::device::Kind::RESISTOR => continue,
                Some(value)
                    if value.is_none()
                        && *size_name == "w"
                        && word.kind == proto::device::Kind::RESISTOR =>
                {
                    continue;
                }
                None => match default {
                    Some(default) => default,
                    None => {
                        return Err(call.fail(format!(
                            "`{}` takes `{size_name} = `, which is left out",
                            word.word
                        )));
                    }
                },
                Some(value) => {
                    let (wanted, bits) = wanted(size_name);
                    int_of(&call, size_name, value, bits, wanted)?
                }
            };
            sizes.insert(size_name, value);
        }
    }
    let device = proto::Device {
        kind: word.kind.into(),
        device_class: class,
        pins,
        width_nm: sizes.get("w").copied(),
        length_nm: sizes.get("l").copied().unwrap_or_default(),
        fingers: sizes.get("fingers").map(|n| *n as i32),
        multiplier: sizes.get("multiplier").map(|n| *n as i32),
        ..Default::default()
    };
    call.host.recorder.borrow_mut().parts.push(Part {
        name,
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
    let given = call
        .host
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

/// A matching preset as stated: its members, and its `electrical` and
/// `without` as given.
fn preset<'v>(
    word: &str,
    members: Value<'v>,
    kwargs: DictRef<'v>,
    call: &Call,
) -> starlark::Result<proto::Preset> {
    let members = strs(call, "members", members, "a list of parts' names")?;
    let keywords = Keywords::new(kwargs);
    let known = ["electrical", "without"];
    if let Some(unknown) = keywords.unknown(&known) {
        return Err(call.fail(format!(
            "`{word}` takes no `{unknown}`: its keywords are {}",
            listed(&known)
        )));
    }
    let electrical = match keywords.given("electrical") {
        None => buffa::MessageField::none(),
        Some(value) => buffa::MessageField::some(proto::Names {
            names: strs(
                call,
                "electrical",
                value,
                "None, for the preset's own, or a list of electrical intents' names",
            )?,
            ..Default::default()
        }),
    };
    let without = match keywords.get("without") {
        None => Vec::new(),
        Some(value) => strs(call, "without", value, "a list of geometric intents' names")?,
    };
    Ok(proto::Preset {
        members,
        electrical,
        without,
        ..Default::default()
    })
}

#[starlark_module]
pub(crate) fn words(builder: &mut GlobalsBuilder) {
    /// The block's parameters message.
    fn p<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "p", kwargs)?;
        let reading = call.host.parameters(&call.place)?;
        Ok(eval.heap().alloc(MessageValue(reading)))
    }

    /// A quantity of `p()` in `unit`, as a float.
    fn value_in<'v>(
        #[starlark(require = pos)] quantity: Value<'v>,
        #[starlark(require = pos)] unit: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "value_in", kwargs)?;
        let Some(reading) = QuantityValue::from_value(quantity) else {
            return Err(call.fail(format!(
                "`quantity` is {}: a quantity, as `p()` reads a `ledare.Quantity`",
                described(quantity)
            )));
        };
        let unit = str_of(&call, "unit", unit, "a unit, a str")?;
        let quantity = quantity_rust_proto::ledare::Quantity {
            value: reading.0.value,
            unit: reading.0.unit.clone(),
            ..Default::default()
        };
        let value = quantity::value_in(&quantity, unit)
            .map_err(|error| call.fail(format!("`value_in`: {error}")))?;
        Ok(eval.heap().alloc(value))
    }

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
        let Some(ports) = call.host.child(field) else {
            let fields: Vec<&str> = call.host.child_fields().collect();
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

    /// The module's ports, in the order of its SPICE pins; called once.
    fn ports<'v>(
        #[starlark(require = pos)] ports: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let call = Call::new(eval);
        no_keywords(&call, "ports", kwargs)?;
        let first = call
            .host
            .recorder
            .borrow()
            .ports
            .as_ref()
            .map(|(_, place)| call.line(place));
        if let Some(line) = first {
            return Err(call.fail(format!("`ports` is called once, and was at line {line}")));
        }
        const WANTED: &str = "a list of ports, as `inp(\"a\")` gives one";
        let Some(list) = ListRef::from_value(ports) else {
            return Err(call.fail(format!("`ports` is {}: {WANTED}", described(ports))));
        };
        let mut declared: Vec<DeclaredPort> = Vec::new();
        let mut taken: Vec<usize> = Vec::new();
        for item in list.content() {
            let Some(port) = PortValue::from_value(*item) else {
                return Err(call.fail(format!("`ports` holds {}: {WANTED}", described(*item))));
            };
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
        }
        let mut recorder = call.host.recorder.borrow_mut();
        for given in taken {
            recorder.given[given].taken = true;
        }
        recorder.ports = Some((declared, call.place));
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
        let first = call
            .host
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
        const WANTED: &str = "a list of intents, as `symmetric(\"a\", \"b\")` gives one";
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
        let mut recorder = call.host.recorder.borrow_mut();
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
        let word = PortWord {
            word: "inp",
            direction: port::Direction::INPUT,
            role: port::Role::SIGNAL,
            clock: false,
        };
        port_word(word, name, kwargs, eval)
    }

    /// An output signal.
    fn out<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let word = PortWord {
            word: "out",
            direction: port::Direction::OUTPUT,
            role: port::Role::SIGNAL,
            clock: false,
        };
        port_word(word, name, kwargs, eval)
    }

    /// An inout signal.
    fn inout<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let word = PortWord {
            word: "inout",
            direction: port::Direction::INOUT,
            role: port::Role::SIGNAL,
            clock: false,
        };
        port_word(word, name, kwargs, eval)
    }

    /// An inout supply.
    fn supply<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let word = PortWord {
            word: "supply",
            direction: port::Direction::INOUT,
            role: port::Role::SUPPLY,
            clock: false,
        };
        port_word(word, name, kwargs, eval)
    }

    /// An inout ground.
    fn ground<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let word = PortWord {
            word: "ground",
            direction: port::Direction::INOUT,
            role: port::Role::GROUND,
            clock: false,
        };
        port_word(word, name, kwargs, eval)
    }

    /// An input bias.
    fn bias<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let word = PortWord {
            word: "bias",
            direction: port::Direction::INPUT,
            role: port::Role::BIAS,
            clock: false,
        };
        port_word(word, name, kwargs, eval)
    }

    /// An input clock, with its complement.
    fn clock<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let word = PortWord {
            word: "clock",
            direction: port::Direction::INPUT,
            role: port::Role::CLOCK,
            clock: true,
        };
        port_word(word, name, kwargs, eval)
    }

    /// An NMOS of the class `class`.
    fn nmos<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] class: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let word = DeviceWord {
            word: "nmos",
            kind: proto::device::Kind::NMOS,
            pins: MOSFET_PINS,
            sizes: MOSFET_SIZES,
        };
        device_word(word, name, class, kwargs, eval)
    }

    /// A PMOS of the class `class`.
    fn pmos<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] class: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let word = DeviceWord {
            word: "pmos",
            kind: proto::device::Kind::PMOS,
            pins: MOSFET_PINS,
            sizes: MOSFET_SIZES,
        };
        device_word(word, name, class, kwargs, eval)
    }

    /// A resistor of the class `class`.
    fn resistor<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] class: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let word = DeviceWord {
            word: "resistor",
            kind: proto::device::Kind::RESISTOR,
            pins: &["a", "b", "body"],
            sizes: &["l", "w", "multiplier"],
        };
        device_word(word, name, class, kwargs, eval)
    }

    /// A capacitor of the class `class`.
    fn capacitor<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] class: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let word = DeviceWord {
            word: "capacitor",
            kind: proto::device::Kind::CAPACITOR,
            pins: &["a", "b"],
            sizes: &["w", "l", "multiplier"],
        };
        device_word(word, name, class, kwargs, eval)
    }

    /// A diode of the class `class`.
    fn diode<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] class: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let word = DeviceWord {
            word: "diode",
            kind: proto::device::Kind::DIODE,
            pins: &["a", "c"],
            sizes: &["w", "l"],
        };
        device_word(word, name, class, kwargs, eval)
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
        let mut pins = Vec::new();
        for port in &ports {
            let Some(value) = keywords.get(port) else {
                return Err(call.fail(format!(
                    "the port `{port}` of the child `{}` is left out: each port of a child is \
                     on a net, or `no_connect()`",
                    child.field
                )));
            };
            pins.push(pin(&call, &name, port, value)?);
        }
        let instance = proto::Instance {
            child: child.field.clone(),
            pins,
            ..Default::default()
        };
        call.host.recorder.borrow_mut().parts.push(Part {
            name,
            place: call.place,
            body: Body::Instance(instance),
        });
        Ok(NoneType)
    }

    /// A pin left open, on a net of its own: `name`, or its part's and its
    /// pin's.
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

/// Refuses a keyword of a call of `word` that isn't `known`.
fn known_keywords(
    call: &Call,
    word: &str,
    keywords: &Keywords,
    known: &[&str],
) -> starlark::Result<()> {
    match keywords.unknown(known) {
        Some(unknown) => {
            let which = match known {
                [one] => format!("its keyword is `{one}`"),
                _ => format!("its keywords are {}", listed(known)),
            };
            Err(call.fail(format!("`{word}` takes no `{unknown}`: {which}")))
        }
        None => Ok(()),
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

/// The intent of a net's classification, `word(net)`, as `case` makes it.
fn net_word<'v>(
    word: &'static str,
    case: fn(Box<proto::Net>) -> proto::declared_intent::Intent,
    net: Value<'v>,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let call = Call::new(eval);
    no_keywords(&call, word, kwargs)?;
    let net = str_of(&call, "net", net, "a net's name, a str")?.to_string();
    let net = proto::Net {
        net,
        ..Default::default()
    };
    intent_value(call, word, case(Box::new(net)), eval)
}

/// The intent of a pair of parts, `word(a, b)`, as `case` makes it.
fn pair_word<'v>(
    word: &'static str,
    case: fn(Box<proto::Pair>) -> proto::declared_intent::Intent,
    a: Value<'v>,
    b: Value<'v>,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let call = Call::new(eval);
    no_keywords(&call, word, kwargs)?;
    let a = str_of(&call, "a", a, "a part's name, a str")?.to_string();
    let b = str_of(&call, "b", b, "a part's name, a str")?.to_string();
    let pair = proto::Pair {
        a,
        b,
        ..Default::default()
    };
    intent_value(call, word, case(Box::new(pair)), eval)
}

/// A dummy switch's ratio, `ratio`: an int `n`, `n / 1`, or a pair of ints,
/// `(n, d)` or `[n, d]`, `n / d`, as given, whose denominator isn't 0; never
/// a float, which can't hold a third.
fn ratio(call: &Call, value: Value) -> starlark::Result<(i64, i64)> {
    const WANTED: &str =
        "a ratio is an int, or a pair of ints, its numerator and its denominator, as `(1, 2)`";
    if value.get_type() == "int" {
        return Ok((int_of(call, "ratio", value, 64, WANTED)?, 1));
    }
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
    let numerator = int_of(call, "ratio", numerator, 64, WANTED)?;
    let denominator = int_of(call, "ratio", denominator, 64, WANTED)?;
    if denominator == 0 {
        return Err(call.fail(format!(
            "`ratio` is {}, whose denominator is 0",
            value.to_repr()
        )));
    }
    Ok((numerator, denominator))
}

/// The intent of one property of a matched group, `word(members)`.
fn group_word<'v>(
    word: &'static str,
    members: Value<'v>,
    kwargs: DictRef<'v>,
    eval: &mut Evaluator<'v, '_, '_>,
) -> starlark::Result<Value<'v>> {
    let call = Call::new(eval);
    no_keywords(&call, word, kwargs)?;
    let members = strs(&call, "members", members, "a list of parts' names")?;
    let group = proto::Group {
        kind: word.to_string(),
        members,
        ..Default::default()
    };
    let intent = proto::declared_intent::Intent::Group(Box::new(group));
    intent_value(call, word, intent, eval)
}

/// The words of the properties of a matched group, one for each of
/// ledare/schematic/intents.py's `GroupIntent`s, by its class's name in
/// snake case: the geometric in the order of its `GEOMETRIC`, then the
/// electrical. A preset's `without` and `electrical` name them so too.
macro_rules! group_words {
    ($($word:ident),* $(,)?) => {
        /// The group properties' words, in their order.
        #[cfg(test)]
        pub(crate) const GROUP_WORDS: &[&str] = &[$(stringify!($word)),*];

        /// The group properties' words: each gives an intent over a list of
        /// parts' names, which `intents` takes.
        #[starlark_module]
        pub(crate) fn group_words(builder: &mut GlobalsBuilder) {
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

/// The intents' words but the group properties': each gives an intent,
/// which `intents` takes.
#[starlark_module]
pub(crate) fn intent_words(builder: &mut GlobalsBuilder) {
    /// The precise matching preset over `members`.
    fn precise_match<'v>(
        #[starlark(require = pos)] members: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        let preset = preset("precise_match", members, kwargs, &call)?;
        let intent = proto::declared_intent::Intent::PreciseMatch(Box::new(preset));
        intent_value(call, "precise_match", intent, eval)
    }

    /// The moderate matching preset over `members`.
    fn moderate_match<'v>(
        #[starlark(require = pos)] members: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        let preset = preset("moderate_match", members, kwargs, &call)?;
        let intent = proto::declared_intent::Intent::ModerateMatch(Box::new(preset));
        intent_value(call, "moderate_match", intent, eval)
    }

    /// The minimal matching preset over `members`.
    fn minimal_match<'v>(
        #[starlark(require = pos)] members: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        let preset = preset("minimal_match", members, kwargs, &call)?;
        let intent = proto::declared_intent::Intent::MinimalMatch(Box::new(preset));
        intent_value(call, "minimal_match", intent, eval)
    }

    /// Two parts related by a symmetry of the circuit.
    fn symmetric<'v>(
        #[starlark(require = pos)] a: Value<'v>,
        #[starlark(require = pos)] b: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let case = proto::declared_intent::Intent::Symmetric;
        pair_word("symmetric", case, a, b, kwargs, eval)
    }

    /// Two alike parts that the layout mirrors, in a circuit without that
    /// symmetry.
    fn mirrored<'v>(
        #[starlark(require = pos)] a: Value<'v>,
        #[starlark(require = pos)] b: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let case = proto::declared_intent::Intent::Mirrored;
        pair_word("mirrored", case, a, b, kwargs, eval)
    }

    /// A net that is a victim of capacitive coupling.
    fn sensitive<'v>(
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let case = proto::declared_intent::Intent::Sensitive;
        net_word("sensitive", case, net, kwargs, eval)
    }

    /// A net that swings and can disturb a sensitive one.
    fn aggressor<'v>(
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let case = proto::declared_intent::Intent::Aggressor;
        net_word("aggressor", case, net, kwargs, eval)
    }

    /// A net whose edges the block's use needs fast.
    fn speed_critical<'v>(
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let case = proto::declared_intent::Intent::SpeedCritical;
        net_word("speed_critical", case, net, kwargs, eval)
    }

    /// A net whose cuts' resistance the block's use needs to vary little.
    fn resistance_critical<'v>(
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let case = proto::declared_intent::Intent::ResistanceCritical;
        net_word("resistance_critical", case, net, kwargs, eval)
    }

    /// A MOSFET's junction with its body, at its drain or its source, that
    /// the circuit may forward-bias, and why.
    fn forward_biased<'v>(
        #[starlark(require = pos)] device: Value<'v>,
        #[starlark(require = pos)] terminal: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        let word = "forward_biased";
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, word, &keywords, &["why"])?;
        let device = str_of(&call, "device", device, "a MOSFET's name, a str")?.to_string();
        let terminal = str_of(
            &call,
            "terminal",
            terminal,
            "a terminal, \"d\" or \"s\", a str",
        )?
        .to_string();
        let why = required_str(&call, word, &keywords, "why", "a reason, a str")?;
        let biased = proto::ForwardBiased {
            device,
            terminal,
            why,
            ..Default::default()
        };
        let intent = proto::declared_intent::Intent::ForwardBiased(Box::new(biased));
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
        let word = "dummy_switch";
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, word, &keywords, &["switch", "node", "ratio"])?;
        let dummy = str_of(&call, "dummy", dummy, "a MOSFET's name, a str")?.to_string();
        let switch = required_str(&call, word, &keywords, "switch", "a MOSFET's name, a str")?;
        let node = required_str(&call, word, &keywords, "node", "a net's name, a str")?;
        let Some(given) = keywords.get("ratio") else {
            return Err(call.fail(format!("`{word}` takes `ratio = `, which is left out")));
        };
        let (numerator, denominator) = ratio(&call, given)?;
        let dummy_switch = proto::DummySwitch {
            dummy,
            switch,
            node,
            numerator,
            denominator,
            ..Default::default()
        };
        let intent = proto::declared_intent::Intent::DummySwitch(Box::new(dummy_switch));
        intent_value(call, word, intent, eval)
    }

    /// The parasitics of the module's mirror images held equal.
    fn parasitic_symmetry<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        let keywords = Keywords::new(kwargs);
        let known = ["nets", "capacitance", "resistance", "exclude_capacitances"];
        if let Some(unknown) = keywords.unknown(&known) {
            return Err(call.fail(format!(
                "`parasitic_symmetry` takes no `{unknown}`: its keywords are {}",
                listed(&known)
            )));
        }
        let nets = match keywords.get("nets") {
            None => Vec::new(),
            Some(nets) => strs(&call, "nets", nets, "a list of nets")?,
        };
        let capacitance = match keywords.get("capacitance") {
            None => true,
            Some(value) => bool_of(&call, "capacitance", value)?,
        };
        let resistance = match keywords.get("resistance") {
            None => true,
            Some(value) => bool_of(&call, "resistance", value)?,
        };
        const PAIRS: &str = "a list of pairs of nets, each a tuple or a list of two";
        let mut exclude_capacitances = Vec::new();
        if let Some(value) = keywords.get("exclude_capacitances") {
            let Some(list) = ListRef::from_value(value) else {
                return Err(call.fail(format!(
                    "`exclude_capacitances` is {}: {PAIRS}",
                    described(value)
                )));
            };
            for item in list.content() {
                let pair = TupleRef::from_value(*item)
                    .map(|tuple| tuple.content().to_vec())
                    .or_else(|| ListRef::from_value(*item).map(|list| list.content().to_vec()));
                let nets: Option<Vec<&str>> = pair
                    .filter(|pair| pair.len() == 2)
                    .and_then(|pair| pair.iter().map(|net| net.unpack_str()).collect());
                let Some(nets) = nets else {
                    let what = match TupleRef::from_value(*item).is_some()
                        || ListRef::from_value(*item).is_some()
                    {
                        true => item.to_repr(),
                        false => described(*item),
                    };
                    return Err(call.fail(format!("`exclude_capacitances` holds {what}: {PAIRS}")));
                };
                exclude_capacitances.push(proto::Pair {
                    a: nets[0].to_string(),
                    b: nets[1].to_string(),
                    ..Default::default()
                });
            }
        }
        let symmetry = proto::ParasiticSymmetry {
            nets,
            capacitance,
            resistance,
            exclude_capacitances,
            ..Default::default()
        };
        let intent = proto::declared_intent::Intent::ParasiticSymmetry(Box::new(symmetry));
        intent_value(call, "parasitic_symmetry", intent, eval)
    }

    /// A MOSFET whose parameters its use ages.
    fn aging_critical<'v>(
        #[starlark(require = pos)] device: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "aging_critical", kwargs)?;
        let device = str_of(&call, "device", device, "a MOSFET's name, a str")?.to_string();
        let aging = proto::AgingCritical {
            device,
            ..Default::default()
        };
        let intent = proto::declared_intent::Intent::AgingCritical(Box::new(aging));
        intent_value(call, "aging_critical", intent, eval)
    }
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
