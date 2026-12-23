// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A script's subcell as a call of its function (procedural_layouts.md,
//! "Subcells"): `subcell(fn, *args, **kwargs)` binds a function of the
//! script's top level to plain values and references, which a row of cells
//! places, each call a cut of its own. A call's cut is named after its
//! function and its arguments ([`cut_name`]), as its part records them
//! (part.proto's `function` and `arguments`), so that the run of the
//! subcell calls the function with them again ([`Called::of_part`]).

use buffa::MessageField;
use part_rust_proto::ledare::stick::{
    Argument, Part, PlainReference, PlainValue, PlainValues, plain_reference, plain_value,
};
use procedural_host::{Calling, Plain};
use reference_kinds::{Kind, Reference};

/// A subcell's call: its cut's name ([`cut_name`]) and the call of its
/// function, its arguments as their binding orders them
/// (`procedural_host::Bound`), so that two calls that bind alike are one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Called {
    /// The cut's name, the function's with its arguments.
    pub name: String,
    /// The call of the function.
    pub calling: Calling,
}

/// The most characters that a cut's name holds, as it names a directory of
/// the build's and of a tool's, `level_<k>/<name>/`, and the subcell in
/// every diagnostic.
pub(crate) const MOST: usize = 120;

impl Called {
    /// The call of `calling`, named after it.
    pub fn new(calling: Calling) -> Called {
        Called {
            name: cut_name(&calling),
            calling,
        }
    }

    /// The call of `function` with no arguments, `subcell(function)`: its
    /// cut is named after the function alone.
    pub fn bare(function: &str) -> Called {
        Called::new(Calling {
            function: function.to_string(),
            positional: Vec::new(),
            named: Vec::new(),
        })
    }

    /// The call whose cut `part` is, as the plan wrote it: its function
    /// with its arguments, or its name's function with none, where it
    /// records none, as for a function of no parameters; or why its record
    /// holds no argument's value.
    pub fn of_part(part: &Part) -> Result<Called, String> {
        if part.function.is_empty() {
            return Ok(Called::bare(&part.name));
        }
        let mut calling = Calling {
            function: part.function.clone(),
            positional: Vec::new(),
            named: Vec::new(),
        };
        for (k, argument) in part.arguments.iter().enumerate() {
            let refused = |why: String| {
                let which = if argument.name.is_empty() {
                    format!("argument {}", k + 1)
                } else {
                    format!("`{}`", argument.name)
                };
                format!("the part {:?}'s {which}: {why}", part.name)
            };
            let value = (argument.value.as_option())
                .ok_or_else(|| "the record holds none".to_string())
                .and_then(plain_of)
                .map_err(refused)?;
            if argument.name.is_empty() {
                calling.positional.push(value);
            } else {
                calling.named.push((argument.name.clone(), value));
            }
        }
        Ok(Called {
            name: part.name.clone(),
            calling,
        })
    }

    /// Whether its cut is named after its function alone: a call of no
    /// arguments, whose part records none.
    pub fn is_bare(&self) -> bool {
        self.calling.positional.is_empty() && self.calling.named.is_empty()
    }

    /// `part` with its call recorded, the function and the arguments that
    /// its run calls again (part.proto's `function` and `arguments`); none
    /// for a call of no arguments, whose part is named after its function,
    /// as a diagram's is.
    pub fn recorded(&self, part: Part) -> Part {
        if self.is_bare() {
            return part;
        }
        let arguments = (self.calling.positional.iter())
            .map(|value| (String::new(), value))
            .chain(
                self.calling
                    .named
                    .iter()
                    .map(|(name, value)| (name.clone(), value)),
            )
            .map(|(name, value)| Argument {
                name,
                value: MessageField::some(value_of(value)),
                ..Default::default()
            })
            .collect();
        Part {
            function: self.calling.function.clone(),
            arguments,
            ..part
        }
    }
}

/// `value` as part.proto's `PlainValue`.
fn value_of(value: &Plain) -> PlainValue {
    let items = |items: &[Plain]| {
        Box::new(PlainValues {
            items: items.iter().map(value_of).collect(),
            ..Default::default()
        })
    };
    let kind = match value {
        Plain::None => plain_value::Kind::None(true),
        Plain::Bool(truth) => plain_value::Kind::Boolean(*truth),
        Plain::Int(number) => plain_value::Kind::Integer(*number),
        Plain::Float(number) => plain_value::Kind::Real(*number),
        Plain::Str(text) => plain_value::Kind::Text(text.clone()),
        Plain::Reference(reference) => plain_value::Kind::Reference(Box::new(PlainReference {
            kind: kind_of(reference.kind).into(),
            name: reference.name.clone(),
            ..Default::default()
        })),
        Plain::List(found) => plain_value::Kind::List(items(found)),
        Plain::Tuple(found) => plain_value::Kind::Tuple(items(found)),
    };
    PlainValue {
        kind: Some(kind),
        ..Default::default()
    }
}

/// `kind` as part.proto's `PlainReference` writes it: one that a script's
/// `Plain` may hold, as the layout host has words for no other.
fn kind_of(kind: Kind) -> plain_reference::Kind {
    match kind {
        Kind::Net => plain_reference::Kind::NET,
        Kind::Terminal => plain_reference::Kind::TERMINAL,
        Kind::Part => plain_reference::Kind::PART,
        Kind::PartPort => plain_reference::Kind::PART_PORT,
        Kind::OwnPort => plain_reference::Kind::OWN_PORT,
        Kind::PortGroup => plain_reference::Kind::PORT_GROUP,
        Kind::DutPortGroup | Kind::Source | Kind::ExtractedNet => {
            plain_reference::Kind::KIND_UNSPECIFIED
        }
    }
}

/// The plain value that part.proto's `value` holds, or why it holds none.
fn plain_of(value: &PlainValue) -> Result<Plain, String> {
    let items = |found: &PlainValues| {
        (found.items.iter().enumerate())
            .map(|(k, item)| plain_of(item).map_err(|why| format!("its item {}: {why}", k + 1)))
            .collect::<Result<Vec<Plain>, String>>()
    };
    Ok(match &value.kind {
        None => return Err("the record holds no value of a kind that this version reads".into()),
        Some(plain_value::Kind::None(_)) => Plain::None,
        Some(plain_value::Kind::Boolean(truth)) => Plain::Bool(*truth),
        Some(plain_value::Kind::Integer(number)) => Plain::Int(*number),
        Some(plain_value::Kind::Real(number)) => Plain::Float(*number),
        Some(plain_value::Kind::Text(text)) => Plain::Str(text.clone()),
        Some(plain_value::Kind::Reference(reference)) => Plain::Reference(Reference {
            kind: match reference.kind.as_known() {
                Some(plain_reference::Kind::NET) => Kind::Net,
                Some(plain_reference::Kind::TERMINAL) => Kind::Terminal,
                Some(plain_reference::Kind::PART) => Kind::Part,
                Some(plain_reference::Kind::PART_PORT) => Kind::PartPort,
                Some(plain_reference::Kind::OWN_PORT) => Kind::OwnPort,
                Some(plain_reference::Kind::PORT_GROUP) => Kind::PortGroup,
                Some(plain_reference::Kind::KIND_UNSPECIFIED) | None => {
                    return Err(format!(
                        "the record's reference {:?} is of no kind that this version reads",
                        reference.name
                    ));
                }
            },
            name: reference.name.clone(),
        }),
        Some(plain_value::Kind::List(found)) => Plain::List(items(found)?),
        Some(plain_value::Kind::Tuple(found)) => Plain::Tuple(items(found)?),
    })
}

/// The name of the cut of `calling` (procedural_layouts.md, "Subcells"):
/// its function's name alone, for a call of no arguments; else the
/// function's name, then its arguments in parentheses, each by position,
/// then each by name, `name=value`, as their binding orders them, those of
/// `**kwargs` last, in the call's order, joined by `,`, as `slice(1)`,
/// `slice(2,side=left)`, `bank([1,2],True)`. A value
/// is written as a script writes it, but a str: bare where it is a name as
/// Starlark reads one, `left`, but not `None`, `True`, `False`, `inf` or
/// `nan`, which another value writes; else `~` and its characters, each but
/// a letter, a digit and `_` as `~` and its UTF-8 bytes in hex, `"M1 M2"`
/// as `~M1~20M2`; a reference as its word around its name so written,
/// `net(tail)`, `term(~M1~2ed)`; and a float with `p` for its point, `0p5`, or in
/// exponent form, `1e20`, where that is shorter, `inf`, `-inf` or `nan`.
///
/// So a name is one call's alone, deterministic, and holds a letter, a
/// digit, `_`, `(`, `)`, `[`, `]`, `,`, `=`, `~`, `-` and `+` alone: no `/`,
/// which a subcell's path keeps for its levels, no `.`, which a cell's
/// pins' names keep for their parts (`row.instance.port`), no `|`, which
/// separates a part from its cells in a flag, and no `%`, space or quote,
/// so that it names a directory of the build and of a tool, and a cell, as
/// it is. A call of arguments holds a `(`, so its name is never a
/// function's.
pub(crate) fn cut_name(calling: &Calling) -> String {
    if calling.positional.is_empty() && calling.named.is_empty() {
        return calling.function.clone();
    }
    let items: Vec<String> = (calling.positional.iter().map(written))
        .chain(
            calling
                .named
                .iter()
                .map(|(name, value)| format!("{name}={}", written(value))),
        )
        .collect();
    format!("{}({})", calling.function, items.join(","))
}

/// The words that a bare str can't be, as other values write them.
const RESERVED: &[&str] = &["None", "True", "False", "inf", "nan"];

/// Whether `text` is a name as Starlark reads one, of ASCII letters,
/// digits and `_`, not starting with a digit.
pub(crate) fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `value` as a cut's name writes it ([`cut_name`]).
fn written(value: &Plain) -> String {
    let items = |items: &[Plain]| items.iter().map(written).collect::<Vec<_>>().join(",");
    match value {
        Plain::None => "None".to_string(),
        Plain::Bool(truth) => if *truth { "True" } else { "False" }.to_string(),
        Plain::Int(number) => number.to_string(),
        Plain::Float(number) => float_written(*number),
        Plain::Str(text) if is_name(text) && !RESERVED.contains(&text.as_str()) => text.clone(),
        // The word of its kind around its name, as a str writes it, `net(tail)`:
        // a str's own brackets are written in hex.
        Plain::Reference(reference) => format!(
            "{}({})",
            reference.kind.word(),
            written(&Plain::Str(reference.name.clone()))
        ),
        Plain::Str(text) => {
            let mut found = String::from("~");
            for c in text.chars() {
                if c.is_ascii_alphanumeric() || c == '_' {
                    found.push(c);
                } else {
                    let mut bytes = [0; 4];
                    for byte in c.encode_utf8(&mut bytes).bytes() {
                        found.push_str(&format!("~{byte:02x}"));
                    }
                }
            }
            found
        }
        Plain::List(found) => format!("[{}]", items(found)),
        Plain::Tuple(found) if found.len() == 1 => format!("({},)", written(&found[0])),
        Plain::Tuple(found) => format!("({})", items(found)),
    }
}

/// `number` as a cut's name writes it: the shortest form that reads back
/// as it, its point a `p`, `0p5`, `2p0`, or in exponent form where that is
/// shorter, `1e20`, `-2p5e-7`; `inf`, `-inf` or `nan`.
fn float_written(number: f64) -> String {
    if number.is_nan() {
        return "nan".to_string();
    }
    if number.is_infinite() {
        return if number > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    let plain = format!("{number}");
    let exponent = format!("{number:e}");
    let mut found = if exponent.len() < plain.len() {
        exponent
    } else {
        plain
    };
    if !found.contains(['.', 'e']) {
        found.push_str(".0");
    }
    found.replace('.', "p")
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
