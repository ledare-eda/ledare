// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A path to a message of the parameters, where a position takes one:
//! `size`'s `ledare.MosfetSize`, a ratio's `ledare.Ratio`
//! (proposals/done/schematic_format.md, "What a file reads"). No formula yields a
//! message, so a path is no formula: it is typed here, against the
//! parameters' descriptors, once, as a formula is typed against its schema,
//! and where its entry's `when` says what holds, as a formula is.

use buffa_descriptor::{DescriptorPool, FieldKind, SingularKind};
use formulas::{Diagnostic, Holds};

use crate::document::Path;
use crate::schema::Schema;

/// A message that a position reads by its path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Message {
    /// A MOSFET's four sizes, which `size` takes.
    MosfetSize,
    /// A dummy switch's ratio.
    Ratio,
}

impl Message {
    /// Its full name.
    pub fn full_name(self) -> &'static str {
        match self {
            Message::MosfetSize => schematic_words::MosfetSize::FULL_NAME,
            Message::Ratio => "ledare.Ratio",
        }
    }
}

/// `path` as written, `p().leg.size`, to its field at `count`.
pub(crate) fn written(path: &Path, count: usize) -> String {
    let mut text = "p()".to_string();
    for field in &path.fields[..count] {
        text.push('.');
        text.push_str(&field.value);
    }
    text
}

/// What a field of `kind` is, as a refusal names it: "an `int32`", "a
/// `ledare.Length`", "an enum, `ledare.MatchGroup.Level`", "a repeated
/// field", "a map".
fn described(pool: &DescriptorPool, kind: &FieldKind) -> String {
    match kind {
        FieldKind::Singular(SingularKind::Scalar(scalar)) => {
            let name = format!("{scalar:?}").to_lowercase();
            let article = if name.starts_with(['a', 'e', 'i', 'o', 'u']) {
                "an"
            } else {
                "a"
            };
            format!("{article} `{name}`")
        }
        FieldKind::Singular(SingularKind::Enum(index)) => {
            format!("an enum, `{}`", pool.enumeration(*index).full_name())
        }
        FieldKind::Singular(SingularKind::Message(index)) => {
            format!("a `{}`", pool.message(*index).full_name())
        }
        FieldKind::List(_) => "a repeated field".to_string(),
        FieldKind::Map { .. } => "a map".to_string(),
    }
}

/// Types `path` at a position that a refusal calls `what`, which takes a
/// path to a `message`, where `holds` does: each field along it a field of
/// the message before it, each but the last a message, and the last a
/// `message`, each of them set, as one marked `LEGACY_REQUIRED` always is
/// and one that may be unset is where `holds` says that it is, as a
/// formula reads them. Or the diagnostic of why it isn't one.
pub(crate) fn type_path(
    schema: &Schema,
    path: &Path,
    message: Message,
    what: &str,
    holds: &Holds,
) -> Result<(), Diagnostic> {
    let pool = schema.pool();
    let mut full_name = schema.parameters().to_string();
    let set = |count: usize| {
        let fields: Vec<String> = path.fields[..count]
            .iter()
            .map(|field| field.value.clone())
            .collect();
        holds.parameter(&fields)
    };
    for (index, field) in path.fields.iter().enumerate() {
        let fields = file_format::fields(pool, &full_name).unwrap_or_default();
        let Some(found) = fields.iter().find(|f| f.name == field.value) else {
            return Err(Diagnostic::new(
                field.range,
                format!(
                    "`{}`, a `{full_name}`, has no field `{}`",
                    written(path, index),
                    field.value
                ),
            ));
        };
        let at = written(path, index + 1);
        let last = index + 1 == path.fields.len();
        let inner = match &found.kind {
            FieldKind::Singular(SingularKind::Message(inner)) => Some(*inner),
            _ => None,
        };
        let refuse = |message: String| Err(Diagnostic::new(path.range, message));
        match (inner, last) {
            (None, false) => {
                return refuse(format!(
                    "`{at}` is {}, which has no fields",
                    described(pool, &found.kind)
                ));
            }
            (Some(_), false) if !found.required && !set(index + 1) => {
                return refuse(format!(
                    "`{at}` may be unset, and a path reads a field of it only where its entry's \
                     `when` says that it is set: a switch `{at} != None`"
                ));
            }
            (Some(inner), false) => full_name = pool.message(inner).full_name().to_string(),
            (Some(inner), true) if pool.message(inner).full_name() == message.full_name() => {
                if !found.required && !set(index + 1) {
                    return refuse(format!(
                        "`{at}` may be unset, and {what} reads a `{}` that is set: one marked \
                         LEGACY_REQUIRED, or one that its entry's `when` says is set, a switch \
                         `{at} != None`",
                        message.full_name()
                    ));
                }
                return Ok(());
            }
            (_, true) => {
                return refuse(format!(
                    "{what} takes a path to a `{}` of `p()`, and `{at}` is {}",
                    message.full_name(),
                    described(pool, &found.kind)
                ));
            }
        }
    }
    Err(Diagnostic::new(
        path.range,
        format!(
            "{what} takes a path to a `{}` of `p()`, and `p()` is the parameters message",
            message.full_name()
        ),
    ))
}
