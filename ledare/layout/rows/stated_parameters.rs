// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `stated_parameters`: what a block's built parameters state of
//! its layout, found by their messages' types, never by a field's name, as
//! layout.py's `parameters_single_cuts`, `parameters_no_matched_enclosures`
//! and the Python drawing's `stated_pins` found them, for the Rust programs that
//! place a block's rows without Python: Stick's rows step (place_rows.rs)
//! and the procedural layout's host (ledare/layout/procedural/), which
//! state them before the rows are placed (proposals/done/procedural_layouts.md,
//! "The placement").
//!
//! - [`message_of`]: the full name of the parameters' message, from the
//!   head of their text, as the build writes it.
//! - [`single_cuts_field`] and [`no_matched_enclosures_field`]: the
//!   statements of the one top-level repeated `ledare.SingleCuts` or
//!   `ledare.NoMatchedEnclosures` field, with its name, each as written;
//!   [`written`] refuses one in the words of its own check, and
//!   [`parameters_single_cuts`] and [`parameters_no_matched_enclosures`]
//!   give a field's statements so checked, as layout.py's functions of
//!   those names give them.
//! - [`stated_pins`]: the pins' places of the one top-level repeated
//!   `ledare.EdgePin` field, checked as whole numbers of nm.

use std::collections::BTreeSet;

use buffa::Message;
use buffa_descriptor::FieldKind;
use buffa_descriptor::SingularKind;
use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage, Value};
use parameters_rust_proto::ledare as parameters;
use python_format::{float_repr, is_space, splitlines};
use statements::Stated;

/// The full name of the message of a block's built parameters, `text`, the
/// file `source`, from its head's `# proto-message:` line. The build writes
/// this line at the head of every block's parameters. A source textproto
/// may have an SPDX notice before its schema header.
pub fn message_of(text: &str, source: &str) -> Result<String, String> {
    let lines = splitlines(text);
    let header = match lines.as_slice() {
        [copyright, license, "", remaining @ ..]
            if copyright.starts_with("# SPDX-FileCopyrightText: ")
                && license.starts_with("# SPDX-License-Identifier: ") =>
        {
            remaining
        }
        remaining => remaining,
    };
    for line in header {
        if !line.starts_with('#') {
            break;
        }
        if let Some((_, name)) = line.split_once("# proto-message:") {
            return Ok(name.trim_matches(is_space).to_string());
        }
    }
    Err(format!("{source} has no `# proto-message:` header"))
}

/// The names of the top-level repeated fields of `message`'s type whose
/// messages are `wanted`, by its full name, in the order of their
/// declaration, by which a block's parameters state what Ledare finds by
/// its type, never by a field's name: refused, in `refusal`'s words of
/// their number and their names, where there are two or more
/// (layout.py's `_stated_field`).
fn stated_field(
    message: &DynamicMessage,
    wanted: &str,
    refusal: impl Fn(usize, &str) -> String,
) -> Result<Option<(String, u32)>, String> {
    let pool = message.pool();
    let full_name = message.message_descriptor().full_name();
    let found: Vec<(String, u32)> = file_format::fields(pool, full_name)
        .unwrap_or_default()
        .into_iter()
        .filter(|field| match field.kind {
            FieldKind::List(SingularKind::Message(index)) => {
                pool.message(index).full_name() == wanted
            }
            _ => false,
        })
        .map(|field| (field.name, field.number))
        .collect();
    if found.len() > 1 {
        let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
        return Err(refusal(found.len(), &names.join(", ")));
    }
    Ok(found.into_iter().next())
}

/// The messages of `message`'s field `number`, a repeated message field,
/// each as `M`.
fn items<M: Message + Default>(message: &DynamicMessage, number: u32) -> Result<Vec<M>, String> {
    let Some(Value::List(items)) = message.field_by_number(number) else {
        return Ok(Vec::new());
    };
    items
        .iter()
        .filter_map(|item| match item {
            Value::Message(item) => Some(item.to_message::<M>().map_err(|e| e.to_string())),
            _ => None,
        })
        .collect()
}

/// Why the pins' places that the parameters state are refused, each a
/// refusal that the drawing step says: in a LayoutError's words, of two
/// fields of stated pins (`Refused`); or in a bare ValueError's, of
/// `units.length_nm`, of a place of no whole nm, NaN or unset (`Value`);
/// or as the Python raised an error of another class, which ended it
/// (`Raised`), its class and its words: `round`'s OverflowError of a place
/// whose nm are infinite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PinsRefused {
    Refused(String),
    Value(String),
    Raised(&'static str, String),
}

/// Checks the pins' places that `parameters` state, in their one top-level
/// repeated `ledare.EdgePin` field: refused, naming `block`, where they
/// have two such fields, and where a pin's place is no whole number of nm
/// (as the Python drawing's `stated_pins` did before its `place` placed them).
pub fn stated_pins(parameters: &DynamicMessage, block: &str) -> Result<(), PinsRefused> {
    let field = stated_field(parameters, "ledare.EdgePin", |count, fields| {
        format!(
            "{block}: the parameters have {count} fields of stated pins ({fields}): a block \
             states where its pins stand in one top-level repeated ledare.EdgePin field"
        )
    })
    .map_err(PinsRefused::Refused)?;
    let Some((_, number)) = field else {
        return Ok(());
    };
    let Some(Value::List(pins)) = parameters.field_by_number(number) else {
        return Ok(());
    };
    for pin in pins {
        let Value::Message(pin) = pin else {
            continue;
        };
        let at = pin
            .message_descriptor()
            .field_by_name("at")
            .and_then(|field| pin.field_by_number(field.number()));
        if let Some(Value::Message(at)) = at {
            length_nm(at)?;
        }
    }
    Ok(())
}

/// The pins' places that `parameters` state (as the Python drawing's `stated_pins` gave them),
/// each its port and its place in nm as the decimal of Python's int, past
/// 64 bits too, None where it states none, in their field's order; refused
/// as [`stated_pins`] refuses them.
pub fn pins(
    parameters: &DynamicMessage,
    block: &str,
) -> Result<Vec<(String, Option<String>)>, PinsRefused> {
    stated_pins(parameters, block)?;
    let field = stated_field(parameters, "ledare.EdgePin", |_, _| String::new())
        .map_err(PinsRefused::Refused)?;
    let Some((_, number)) = field else {
        return Ok(Vec::new());
    };
    let Some(Value::List(pins)) = parameters.field_by_number(number) else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for pin in pins {
        let Value::Message(pin) = pin else {
            continue;
        };
        let field = |name: &str| {
            pin.message_descriptor()
                .field_by_name(name)
                .and_then(|field| pin.field_by_number(field.number()))
        };
        let port = match field("port") {
            Some(Value::String(port)) => port.to_string(),
            _ => String::new(),
        };
        let at = match field("at") {
            Some(Value::Message(at)) => Some(match file_format::length_nm(at) {
                Ok(nm) => nm.to_string(),
                // Past 64 bits, Python's int of the rounded double.
                Err(file_format::LengthError::Beyond64Bits(um)) => {
                    format!("{:.0}", (um * 1000.0).round())
                }
                // What `stated_pins` refused already.
                Err(_) => String::new(),
            }),
            _ => None,
        };
        found.push((port, at));
    }
    Ok(found)
}

/// Whether `length`, a `ledare.Length`, is a whole number of nm, refused as
/// Python's `units.length_nm` refuses it, which a pin's place is read by: a
/// number of nm beyond a 64-bit integer, which Python's ints hold, is one;
/// but not µm whose nm are infinite, infinite µm or µm whose nm overflow a
/// double, of which Python's `round` raised an OverflowError, nor NaN, of
/// which it raised a ValueError.
fn length_nm(length: &DynamicMessage) -> Result<(), PinsRefused> {
    use file_format::LengthError;
    let infinite = || {
        PinsRefused::Raised(
            "OverflowError",
            "cannot convert float infinity to integer".to_string(),
        )
    };
    match file_format::length_nm(length) {
        Err(LengthError::Beyond64Bits(um)) if (um * 1000.0).is_infinite() => Err(infinite()),
        Ok(_) | Err(LengthError::Beyond64Bits(_)) => Ok(()),
        Err(LengthError::NoValue) => Err(PinsRefused::Value("length is unset".to_string())),
        Err(LengthError::NotWhole(um)) => Err(PinsRefused::Value(format!(
            "{} um is not a whole number of nanometers",
            float_repr(um)
        ))),
        Err(LengthError::NotFinite(um)) if um.is_nan() => Err(PinsRefused::Value(
            "cannot convert float NaN to integer".to_string(),
        )),
        Err(LengthError::NotFinite(_)) => Err(infinite()),
    }
}

/// `values` as statements.py's `_side` writes a side of a statement: sorted,
/// each once.
fn side(values: &[String]) -> Vec<String> {
    values
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// `statement`, refused in the words of its own check (`stated_problem`),
/// as layout.py's `_written` refuses a statement as written.
pub fn written(statement: Stated) -> Result<Stated, String> {
    match statements::stated_problem(&statement) {
        Some(wrong) => Err(wrong),
        None => Ok(statement),
    }
}

/// The statements that a block's parameters hold in a field of theirs:
/// the field's name, and its statements as written, each a side sorted as
/// statements.py's `_side` sorts it, but unchecked ([`written`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// The field's name, `single_cuts`.
    pub name: String,
    /// Its statements, in its order.
    pub statements: Vec<Stated>,
}

/// The statements of nets that keep single cuts that `parameters` hold in
/// their one top-level repeated `ledare.SingleCuts` field, with its name;
/// None where the message has no such field. Refused where they have two
/// such fields (layout.py's `parameters_single_cuts`, before `_written`).
pub fn single_cuts_field(parameters: &DynamicMessage) -> Result<Option<Field>, String> {
    let field = stated_field(parameters, "ledare.SingleCuts", |count, fields| {
        format!(
            "the parameters have {count} fields of single cuts ({fields}): a block states \
             them in one top-level repeated ledare.SingleCuts field"
        )
    })?;
    let Some((name, number)) = field else {
        return Ok(None);
    };
    let statements = items::<parameters::SingleCuts>(parameters, number)?
        .into_iter()
        .map(|stated| {
            let mut at = stated.at.clone();
            at.sort();
            Stated::SingleCuts(statements::SingleCuts {
                nets: side(&stated.nets),
                why: stated.why.clone().unwrap_or_default(),
                at,
            })
        })
        .collect();
    Ok(Some(Field { name, statements }))
}

/// The statements of matched devices whose cuts keep their layers' own
/// least enclosures that `parameters` hold in their one top-level repeated
/// `ledare.NoMatchedEnclosures` field, with its name; None where the
/// message has no such field. Refused where they have two such fields
/// (layout.py's `parameters_no_matched_enclosures`, before `_written`).
pub fn no_matched_enclosures_field(parameters: &DynamicMessage) -> Result<Option<Field>, String> {
    let field = stated_field(parameters, "ledare.NoMatchedEnclosures", |count, fields| {
        format!(
            "the parameters have {count} fields of matched devices' least enclosures \
             ({fields}): a block states them in one top-level repeated \
             ledare.NoMatchedEnclosures field"
        )
    })?;
    let Some((name, number)) = field else {
        return Ok(None);
    };
    let statements = items::<parameters::NoMatchedEnclosures>(parameters, number)?
        .into_iter()
        .map(|stated| {
            Stated::NoMatchedEnclosures(statements::NoMatchedEnclosures {
                devices: side(&stated.devices),
                why: stated.why.clone().unwrap_or_default(),
            })
        })
        .collect();
    Ok(Some(Field { name, statements }))
}

/// `field`'s statements, each refused in the words of its own check
/// ([`written`]); none where there is no field.
fn checked(field: Option<Field>) -> Result<Vec<Stated>, String> {
    field
        .map(|field| field.statements)
        .unwrap_or_default()
        .into_iter()
        .map(written)
        .collect()
}

/// The statements of nets that keep single cuts that `parameters` hold in
/// their one top-level repeated `ledare.SingleCuts` field: refused where
/// they have two such fields, or a statement that its own check refuses
/// (layout.py's `parameters_single_cuts`).
pub fn parameters_single_cuts(parameters: &DynamicMessage) -> Result<Vec<Stated>, String> {
    checked(single_cuts_field(parameters)?)
}

/// The statements of matched devices whose cuts keep their layers' own
/// least enclosures that `parameters` hold in their one top-level repeated
/// `ledare.NoMatchedEnclosures` field: refused where they have two such
/// fields, or a statement that its own check refuses (layout.py's
/// `parameters_no_matched_enclosures`).
pub fn parameters_no_matched_enclosures(
    parameters: &DynamicMessage,
) -> Result<Vec<Stated>, String> {
    checked(no_matched_enclosures_field(parameters)?)
}

#[cfg(test)]
#[path = "stated_parameters_tests.rs"]
mod tests;
