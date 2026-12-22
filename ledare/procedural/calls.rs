// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A call of a function of the script's own that a host makes itself, with
//! arguments that the script gave it: the function's parameters, as its
//! `def` states them ([`Parameter`]); the arguments, plain values, which a
//! host can keep apart from the run that made them and give again to
//! another ([`Plain`]); and how a call's arguments bind to the parameters,
//! by Starlark's rules ([`bind`]), which a host checks a call by where the
//! script makes it, before it calls the function itself, in another run
//! ([`Calling`], `evaluate_call`). The layout's host calls a subcell's
//! function so (procedural_layouts.md, "Subcells").

use std::collections::BTreeMap;
use std::fmt::Write;

use starlark::values::float::StarlarkFloat;
use starlark::values::list::{AllocList, ListRef};
use starlark::values::tuple::{AllocTuple, TupleRef};
use starlark::values::{UnpackValue, Value, ValueLike};

use reference_kinds::Reference;
use starlark::docs::{DocItem, DocMember};
use starlark::eval::Evaluator;

use crate::references::ReferenceValue;
use crate::run::Host;
use crate::words::described;

/// A parameter of a function that the script's top level defines, as its
/// `def` states it, in its order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parameter {
    /// One given by position or by name, `a`, or with a default, `a = 1`;
    /// by name alone after `*` or `*args`, by position alone before `/`.
    Normal {
        /// Its name.
        name: String,
        /// Whether it has a default, which a call may leave it to.
        default: bool,
    },
    /// `/`: the parameters before it are given by position alone.
    Slash,
    /// `*`: the parameters after it are given by name alone.
    NoArgs,
    /// `*args`, which takes the arguments by position beyond the others.
    Args(String),
    /// `**kwargs`, which takes the arguments by name that no other does.
    KwArgs(String),
}

/// A plain value, which a host keeps apart from the run that made it and
/// gives again to another: None, a bool, an int within a signed 64 bits, a
/// finite float, a str, a reference, or a list or a tuple of those, which
/// holds no list or tuple. A reference is its kind and its name alone, and
/// the other run looks it up in its own circuit.
#[derive(Clone, Debug, PartialEq)]
pub enum Plain {
    /// None.
    None,
    /// A bool.
    Bool(bool),
    /// An int within 64 bits.
    Int(i64),
    /// A finite float.
    Float(f64),
    /// A str.
    Str(String),
    /// A reference to a circuit's object.
    Reference(Reference),
    /// A list of plain values that hold no list or tuple.
    List(Vec<Plain>),
    /// A tuple of plain values that hold no list or tuple.
    Tuple(Vec<Plain>),
}

/// What a plain value is, as a refusal of another says it.
pub const PLAIN: &str = "a plain value: None, a bool, an int within a signed 64 bits, a finite \
                         float, a str, a reference, or a list or a tuple of those, which holds no \
                         list or tuple";

impl Plain {
    /// `value` as a plain value, or what it is, in words, where it is none:
    /// "a dict", "a function", "an int beyond 64 bits", "a float that isn't
    /// finite", "a list that holds a list".
    pub fn of(value: Value) -> Result<Plain, String> {
        if let Some(scalar) = Plain::scalar(value)? {
            return Ok(scalar);
        }
        let (items, list) = if let Some(list) = ListRef::from_value(value) {
            (list.content(), true)
        } else if let Some(tuple) = TupleRef::from_value(value) {
            (tuple.content(), false)
        } else {
            return Err(described(value));
        };
        let mut found = Vec::with_capacity(items.len());
        for item in items {
            match Plain::scalar(*item) {
                Ok(Some(scalar)) => found.push(scalar),
                Ok(None) => {
                    return Err(format!(
                        "{} that holds {}",
                        described(value),
                        described(*item)
                    ));
                }
                Err(words) => return Err(format!("{} that holds {words}", described(value))),
            }
        }
        Ok(if list {
            Plain::List(found)
        } else {
            Plain::Tuple(found)
        })
    }

    /// `value` as a plain value that holds none, None where it is another
    /// kind, or what it is where it is an int beyond 64 bits or a float that
    /// isn't finite.
    fn scalar(value: Value) -> Result<Option<Plain>, String> {
        if value.is_none() {
            return Ok(Some(Plain::None));
        }
        if let Some(truth) = value.unpack_bool() {
            return Ok(Some(Plain::Bool(truth)));
        }
        if let Some(text) = value.unpack_str() {
            return Ok(Some(Plain::Str(text.to_string())));
        }
        if let Some(value) = ReferenceValue::from_value(value) {
            return Ok(Some(Plain::Reference(value.reference.clone())));
        }
        if let Some(float) = value.downcast_ref::<StarlarkFloat>() {
            // A float that isn't finite is refused: NaN equals nothing, not
            // itself, so a call of it would be no call that another, or
            // its own replay, could be held equal to.
            if !float.0.is_finite() {
                return Err(format!("a float that isn't finite, {}", value.to_str()));
            }
            return Ok(Some(Plain::Float(float.0)));
        }
        if value.get_type() == "int" {
            return match i64::unpack_value(value) {
                Ok(Some(number)) => Ok(Some(Plain::Int(number))),
                _ => Err(format!("an int beyond 64 bits, {}", value.to_str())),
            };
        }
        Ok(None)
    }

    /// The value in the run that `eval` makes, a reference looked up by the
    /// run's host; or why it has none, naming the item of a list or a tuple.
    pub(crate) fn value<'v>(&self, eval: &mut Evaluator<'v, '_, '_>) -> Result<Value<'v>, String> {
        let heap = eval.heap();
        let items = |items: &[Plain], eval: &mut Evaluator<'v, '_, '_>| {
            (items.iter().enumerate())
                .map(|(k, item)| {
                    item.value(eval)
                        .map_err(|why| format!("its item {}: {why}", k + 1))
                })
                .collect::<Result<Vec<Value<'v>>, String>>()
        };
        Ok(match self {
            Plain::None => Value::new_none(),
            Plain::Bool(truth) => Value::new_bool(*truth),
            Plain::Int(number) => heap.alloc(*number),
            Plain::Float(number) => heap.alloc(StarlarkFloat(*number)),
            Plain::Str(text) => heap.alloc(text.as_str()),
            Plain::Reference(reference) => match Host::of(eval).circuit() {
                Some(circuit) => (circuit.resolve)(eval, reference)?,
                None => heap.alloc(ReferenceValue::new(reference.clone())),
            },
            Plain::List(found) => heap.alloc(AllocList(items(found, eval)?)),
            Plain::Tuple(found) => heap.alloc(AllocTuple(items(found, eval)?)),
        })
    }

    /// Whether a function's default that a script writes as this value
    /// writes is this value exactly, and holds nothing that the function
    /// could share with its caller: None, a bool, an int, a str, a reference,
    /// a float written without an exponent, or a tuple of those. A script
    /// writes each of those as no other value, so the same text is the same
    /// value, 1, 1.0 and True apart, -0.0 and 0.0 apart too; but a float written with
    /// an exponent is rounded, `1e30` standing for others too, and a list
    /// is mutable, a default of it the one list that every call shares, so
    /// that neither equals a default by its text (`defaults`).
    pub fn is_its_text(&self) -> bool {
        match self {
            Plain::None | Plain::Bool(_) | Plain::Int(_) | Plain::Str(_) | Plain::Reference(_) => {
                true
            }
            Plain::Float(number) => !StarlarkFloat(*number).to_string().contains('e'),
            Plain::List(_) => false,
            Plain::Tuple(items) => items.iter().all(Plain::is_its_text),
        }
    }

    /// The value as a script writes it, `1`, `"a"`, `[1, 2]`, `(1,)`.
    pub fn repr(&self) -> String {
        let mut text = String::new();
        let _ = match self {
            Plain::None => write!(text, "None"),
            Plain::Bool(truth) => write!(text, "{}", if *truth { "True" } else { "False" }),
            Plain::Int(number) => write!(text, "{number}"),
            Plain::Float(number) => write!(text, "{}", StarlarkFloat(*number)),
            Plain::Str(words) => write!(text, "{words:?}"),
            Plain::Reference(reference) => write!(text, "{reference}"),
            Plain::List(items) => write!(text, "[{}]", reprs(items)),
            Plain::Tuple(items) if items.len() == 1 => write!(text, "({},)", items[0].repr()),
            Plain::Tuple(items) => write!(text, "({})", reprs(items)),
        };
        text
    }
}

/// `items` as a script writes them in a list, `1, "a"`.
fn reprs(items: &[Plain]) -> String {
    items.iter().map(Plain::repr).collect::<Vec<_>>().join(", ")
}

/// A call that a host makes of a function of the script's own, `function`,
/// once the script's top level has run, with its arguments by position,
/// then by name: as the layout's host calls a subcell's function with the
/// arguments that `subcell` was given.
#[derive(Clone, Debug, PartialEq)]
pub struct Calling {
    /// The function's name, a `def` of the script's top level.
    pub function: String,
    /// The arguments by position, in their order.
    pub positional: Vec<Plain>,
    /// The arguments by name, each with its name, in their order.
    pub named: Vec<(String, Plain)>,
}

impl Calling {
    /// The call as a script writes it, `slice(1, side = "left")`.
    pub fn repr(&self) -> String {
        let items: Vec<String> = (self.positional.iter().map(Plain::repr))
            .chain(
                self.named
                    .iter()
                    .map(|(name, value)| format!("{name} = {}", value.repr())),
            )
            .collect();
        format!("{}({})", self.function, items.join(", "))
    }
}

/// One of a call's arguments, as its binding takes it: the argument by
/// position at its index, or the one by name at its index among those by
/// name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Given {
    /// The argument by position at the index.
    Position(usize),
    /// The argument by name at the index among those by name.
    Name(usize),
}

/// How a call's arguments bind to a function's parameters, in one form
/// whatever the call's: each parameter that a call gives an argument by
/// position, or by name, from the first on, as long as each gives one, by
/// position, then the arguments of `*args` by position; then each other
/// parameter that the call gives, of those that it may give by name, by
/// name, sorted by their names, and the arguments of `**kwargs`, by name,
/// in the call's order, which the function sees as its `**kwargs`' order. A
/// parameter that a call leaves to its default is none of them, and so is
/// one that it gives its default's value, where no argument of `*args`
/// follows it. So two calls that bind the same values to the same
/// parameters bind alike, as `f(1)` and `f(a = 1)` of `def f(a):`, and
/// `f(1, c = 2)`, `f(c = 2, a = 1)` and `f(1, 0, 2)` of
/// `def f(a, b = 0, c = 0):`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bound {
    /// The arguments by position.
    pub positional: Vec<Given>,
    /// The arguments by name, each with the parameter's name, or the name
    /// that `**kwargs` takes it by.
    pub named: Vec<(String, Given)>,
}

impl Bound {
    /// `positional` and `named`, a call's arguments in its order, in the
    /// binding's form: the call that binds them alike ([`Bound`]).
    pub fn arguments<T: Clone>(
        &self,
        positional: &[T],
        named: &[(String, T)],
    ) -> (Vec<T>, Vec<(String, T)>) {
        let value = |given: Given| match given {
            Given::Position(k) => positional[k].clone(),
            Given::Name(k) => named[k].1.clone(),
        };
        (
            self.positional.iter().map(|&given| value(given)).collect(),
            self.named
                .iter()
                .map(|(name, given)| (name.clone(), value(*given)))
                .collect(),
        )
    }
}

/// How a call of a function whose parameters are `parameters` binds its
/// `positional` arguments by position and its arguments by the names of
/// `named`, in their order, by Starlark's rules ([`Bound`]): each by
/// position to the parameters from the first on, but those after `*` or
/// `*args`, the rest to `*args`; each by name to the parameter of its name,
/// but one before `/`, the rest to `**kwargs`. `at_default` says whether
/// the argument that binds the parameter of a name is its default's value
/// ([`defaults`]). Refused, in words that follow "the call", where an
/// argument by position has no parameter, one by name names none, a
/// parameter is given twice, or one without a default is given none.
pub fn bind(
    parameters: &[Parameter],
    positional: usize,
    named: &[&str],
    at_default: &dyn Fn(&str, Given) -> bool,
) -> Result<Bound, String> {
    // The parameters by position, each with its default and whether it is
    // by position alone; those by name alone; `*args` and `**kwargs`.
    let slash = parameters.iter().position(|p| *p == Parameter::Slash);
    let mut by_position: Vec<(&str, bool, bool)> = Vec::new();
    let mut by_name: Vec<(&str, bool)> = Vec::new();
    let (mut args, mut kwargs, mut starred) = (false, false, false);
    for (k, parameter) in parameters.iter().enumerate() {
        match parameter {
            Parameter::Normal { name, default } if starred => by_name.push((name, *default)),
            Parameter::Normal { name, default } => {
                by_position.push((name, *default, slash.is_some_and(|s| k < s)))
            }
            Parameter::Slash => {}
            Parameter::NoArgs => starred = true,
            Parameter::Args(_) => (args, starred) = (true, true),
            Parameter::KwArgs(_) => kwargs = true,
        }
    }
    let mut bound: BTreeMap<&str, Given> = BTreeMap::new();
    let mut extra_positional: Vec<Given> = Vec::new();
    for k in 0..positional {
        match by_position.get(k) {
            Some((name, _, _)) => {
                bound.insert(name, Given::Position(k));
            }
            None if args => extra_positional.push(Given::Position(k)),
            None => {
                let most = by_position.len();
                return Err(format!(
                    "gives {positional} argument{} by position, where the function takes {} \
                     at most",
                    if positional == 1 { "" } else { "s" },
                    if most == 0 {
                        "none".to_string()
                    } else {
                        most.to_string()
                    }
                ));
            }
        }
    }
    let mut extra_named: Vec<(String, Given)> = Vec::new();
    for (k, &name) in named.iter().enumerate() {
        let known = by_position
            .iter()
            .find(|(p, _, alone)| *p == name && !alone)
            .map(|(p, _, _)| *p)
            .or_else(|| by_name.iter().find(|(p, _)| *p == name).map(|(p, _)| *p));
        match known {
            Some(parameter) if bound.contains_key(parameter) => {
                return Err(format!("gives `{name}` twice, by position and by name"));
            }
            Some(parameter) => {
                bound.insert(parameter, Given::Name(k));
            }
            None if kwargs => extra_named.push((name.to_string(), Given::Name(k))),
            None if by_position.iter().any(|(p, _, alone)| *p == name && *alone) => {
                return Err(format!(
                    "gives `{name}` by name, which the function takes by position alone, before \
                     its `/`"
                ));
            }
            None => {
                return Err(format!(
                    "gives `{name}`, which is no parameter of the function"
                ));
            }
        }
    }
    let missing = (by_position
        .iter()
        .map(|(name, default, _)| (*name, *default)))
    .chain(by_name.iter().copied())
    .find(|(name, default)| !default && !bound.contains_key(name));
    if let Some((name, _)) = missing {
        return Err(format!(
            "gives no `{name}`, which the function takes without a default"
        ));
    }
    // Those by position from the first on, as long as each is given, other
    // than its default's value, but where arguments of `*args` follow; the
    // rest by name, sorted; then those of `**kwargs`, in the call's order.
    let given = |name: &str, droppable: bool| {
        bound
            .get(name)
            .copied()
            .filter(|&g| !(droppable && at_default(name, g)))
    };
    let mut found = Bound {
        positional: Vec::new(),
        named: Vec::new(),
    };
    let mut gap = false;
    for (name, _, _) in &by_position {
        match given(name, extra_positional.is_empty()) {
            Some(g) if !gap => found.positional.push(g),
            Some(g) => found.named.push((name.to_string(), g)),
            None => gap = true,
        }
    }
    found.positional.extend(extra_positional);
    for (name, _) in &by_name {
        if let Some(g) = given(name, true) {
            found.named.push((name.to_string(), g));
        }
    }
    found.named.sort_by(|a, b| a.0.cmp(&b.0));
    found.named.extend(extra_named);
    Ok(found)
}

/// The default of each parameter of `function`, a function that the
/// script's top level defines, by its name, as a script writes its value
/// (`repr`), which Starlark evaluated where the `def` stands; none of a
/// parameter without one, or of a value that is no function. A plain value
/// equals a default of the same text only where it is its text
/// ([`Plain::is_its_text`]).
pub fn defaults(function: Value) -> BTreeMap<String, String> {
    let DocItem::Member(DocMember::Function(documented)) = function.documentation() else {
        return BTreeMap::new();
    };
    let params = &documented.params;
    (params.pos_only.iter())
        .chain(&params.pos_or_named)
        .chain(&params.named_only)
        .filter_map(|p| Some((p.name.clone(), p.default_value.clone()?)))
        .collect()
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
