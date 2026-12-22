// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `stated_parameters`: what a block's built parameters state of
//! its layout, found by their messages' types, never by a field's name, as
//! layout.py's `parameters_single_cuts` and `parameters_no_matched_enclosures`
//! found them, for the Rust programs that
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

use std::collections::BTreeSet;

use buffa::Message;
use buffa_descriptor::FieldKind;
use buffa_descriptor::SingularKind;
use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage, Value};
use parameters_rust_proto::ledare as parameters;
use python_format::{is_space, splitlines};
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
