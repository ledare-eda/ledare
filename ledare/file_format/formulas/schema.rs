// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The `Schema`: what a block's formulas read, `p()`'s fields and `pdk()`'s
//! values, from its parameters' descriptor and its PDKs.

use std::collections::BTreeMap;

use buffa_descriptor::{DescriptorPool, FieldKind, ScalarType, SingularKind};

use crate::diagnostic::Diagnostic;
use crate::tree::Span;

/// A PDK, by the name that a block's parameters files are keyed by.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pdk(String);

impl Pdk {
    /// The PDK named `name`, such as `"gf180mcuD"`.
    pub fn new(name: impl Into<String>) -> Pdk {
        Pdk(name.into())
    }

    /// Its name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The parameters' field types and the block's PDKs, which type a file's
/// formulas at reading (stick_format.md, "Typing from the parameters'
/// descriptor").
#[derive(Clone, Debug, PartialEq)]
pub struct Schema {
    /// The messages that `p()` reaches, the parameters message first.
    messages: Vec<MessageSchema>,
    /// The PDKs, sorted by name.
    pdks: Vec<Pdk>,
}

/// A message's fields, by name.
#[derive(Clone, Debug, PartialEq)]
pub struct MessageSchema {
    /// Its full name, `ledare.MosfetSize`.
    pub full_name: String,
    fields: BTreeMap<String, Reading>,
}

impl MessageSchema {
    /// How a formula reads the field `name`, if the message has one.
    pub fn field(&self, name: &str) -> Option<&Reading> {
        self.fields.get(name)
    }
}

/// How a formula reads a field.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    /// `int32`, `int64` or `uint32`: an `Int`, `default` where unset.
    Int {
        /// Its value where unset.
        default: i64,
    },
    /// `bool`: a `Bool`.
    Bool {
        /// Its value where unset.
        default: bool,
    },
    /// `string`: a `Str`.
    Str {
        /// Its value where unset.
        default: String,
    },
    /// An enum: the string type of its values' names in lower case, in the
    /// order that the descriptor lists them.
    Enum {
        /// Its values' names in lower case.
        values: Vec<String>,
        /// Its value where unset.
        default: String,
    },
    /// `ledare.Length`: an `Int`, in nm, or an `Int?` where it may be unset.
    Length {
        /// Whether it is marked `LEGACY_REQUIRED`, so always set.
        required: bool,
    },
    /// `repeated ledare.EdgePin`: `Pins`.
    Pins,
    /// Another message, whose fields a further `.field` reads, of
    /// [`Schema`]'s messages at `index`.
    Message {
        /// Its index among the schema's messages.
        index: usize,
        /// Whether it is marked `LEGACY_REQUIRED`, so always set.
        required: bool,
    },
    /// A field that a formula can't read: `what` it is.
    Unreadable {
        /// What it is, as a diagnostic says: "a `double`".
        what: String,
    },
}

const LENGTH: &str = "ledare.Length";
const EDGE_PIN: &str = "ledare.EdgePin";
/// A ratio, which a formula can't read (stick_format.md, "Typing from the
/// parameters' descriptor"), though its fields are integers.
const RATIO: &str = "ledare.Ratio";

impl Schema {
    /// The schema of the parameters message `parameters` (its full name, such
    /// as `blocks.ota.OtaParameters`) of the descriptors in `pool`, for a
    /// block on `pdks`, the PDKs that its parameters files are keyed by.
    ///
    /// Whether a field is required, and its `[default = ...]`, are as
    /// `file_format::fields` reads them, from the raw `FileDescriptorProto` where
    /// buffa answers otherwise (proposals/done/stick.md, "The protobuf
    /// library").
    pub fn new(
        pool: &DescriptorPool,
        parameters: &str,
        pdks: &[Pdk],
    ) -> Result<Schema, Vec<Diagnostic>> {
        let fail = |message: String| Err(vec![Diagnostic::new(Span::default(), message)]);
        if pool.message_by_name(parameters).is_none() {
            return fail(format!("the descriptor set has no message `{parameters}`"));
        }
        if pdks.is_empty() {
            return fail(format!("`{parameters}`'s block has no PDKs"));
        }
        let mut sorted = pdks.to_vec();
        sorted.sort();
        sorted.dedup();
        if sorted.len() != pdks.len() {
            return fail("a PDK is given twice".to_string());
        }
        Ok(Schema {
            messages: Schema::messages(pool, parameters),
            pdks: sorted,
        })
    }

    /// The schema of the parameters message `parameters` of the descriptors
    /// in `pool`, for a format that reads no PDK, as a drawn schematic's
    /// file (proposals/done/schematic_format.md, "What a file reads"): it has no
    /// PDKs, its front end refuses `pdk()` where it reads one, and an
    /// [`Evaluator::without_pdk`](crate::Evaluator::without_pdk) evaluates
    /// its formulas. Or why the pool has no such message.
    pub fn without_pdks(
        pool: &DescriptorPool,
        parameters: &str,
    ) -> Result<Schema, Vec<Diagnostic>> {
        if pool.message_by_name(parameters).is_none() {
            return Err(vec![Diagnostic::new(
                Span::default(),
                format!("the descriptor set has no message `{parameters}`"),
            )]);
        }
        Ok(Schema {
            messages: Schema::messages(pool, parameters),
            pdks: Vec::new(),
        })
    }

    /// The messages that `p()` reaches of `parameters`, a message of
    /// `pool`, the parameters message first.
    fn messages(pool: &DescriptorPool, parameters: &str) -> Vec<MessageSchema> {
        let mut builder = Builder {
            pool,
            indices: BTreeMap::new(),
            messages: Vec::new(),
        };
        builder.message(parameters);
        builder.messages
    }

    /// The full name of the parameters message.
    pub fn parameters(&self) -> &str {
        &self.messages[0].full_name
    }

    /// The block's PDKs, sorted by name; none for a format that reads no
    /// PDK ([`Schema::without_pdks`]).
    pub fn pdks(&self) -> &[Pdk] {
        &self.pdks
    }

    /// The parameters message's index.
    pub fn root(&self) -> usize {
        0
    }

    /// The message at `index`.
    pub fn message(&self, index: usize) -> &MessageSchema {
        &self.messages[index]
    }

    /// A schema of no fields and no PDKs, which types nothing: what a
    /// formatter reads with, as it types no formula.
    pub fn empty() -> Schema {
        Schema {
            messages: vec![MessageSchema {
                full_name: String::new(),
                fields: BTreeMap::new(),
            }],
            pdks: Vec::new(),
        }
    }
}

struct Builder<'a> {
    pool: &'a DescriptorPool,
    indices: BTreeMap<String, usize>,
    messages: Vec<MessageSchema>,
}

impl Builder<'_> {
    /// The index of the message `full_name`, added with the messages that it
    /// reaches if it isn't yet.
    fn message(&mut self, full_name: &str) -> usize {
        if let Some(index) = self.indices.get(full_name) {
            return *index;
        }
        let index = self.messages.len();
        self.indices.insert(full_name.to_string(), index);
        self.messages.push(MessageSchema {
            full_name: full_name.to_string(),
            fields: BTreeMap::new(),
        });
        let pool = self.pool;
        let mut fields = BTreeMap::new();
        for field in file_format::fields(pool, full_name)
            .expect("the pool links every message that a field names")
        {
            let (required, default) = (field.required, field.default);
            let reading = match field.kind {
                FieldKind::Singular(SingularKind::Scalar(scalar)) => {
                    scalar_reading(scalar, default)
                }
                FieldKind::Singular(SingularKind::Enum(enum_index)) => {
                    let values: Vec<String> = pool
                        .enumeration(enum_index)
                        .values()
                        .iter()
                        .map(|value| value.name().to_lowercase())
                        .collect();
                    let default = default
                        .map(|name| name.to_lowercase())
                        .or_else(|| values.first().cloned())
                        .unwrap_or_default();
                    Reading::Enum { values, default }
                }
                FieldKind::Singular(SingularKind::Message(message_index)) => {
                    let name = pool.message(message_index).full_name().to_string();
                    if name == LENGTH {
                        Reading::Length { required }
                    } else if name == RATIO {
                        Reading::Unreadable {
                            what: format!("a `{RATIO}`"),
                        }
                    } else {
                        Reading::Message {
                            index: self.message(&name),
                            required,
                        }
                    }
                }
                FieldKind::List(SingularKind::Message(message_index))
                    if pool.message(message_index).full_name() == EDGE_PIN =>
                {
                    Reading::Pins
                }
                FieldKind::List(_) => Reading::Unreadable {
                    what: "a repeated field".to_string(),
                },
                FieldKind::Map { .. } => Reading::Unreadable {
                    what: "a map".to_string(),
                },
            };
            fields.insert(field.name, reading);
        }
        self.messages[index].fields = fields;
        index
    }
}

fn scalar_reading(scalar: ScalarType, default: Option<String>) -> Reading {
    match scalar {
        ScalarType::Int32 | ScalarType::Int64 | ScalarType::Uint32 => Reading::Int {
            default: default.and_then(|d| d.parse().ok()).unwrap_or(0),
        },
        ScalarType::Bool => Reading::Bool {
            default: default.as_deref() == Some("true"),
        },
        ScalarType::String => Reading::Str {
            default: default.unwrap_or_default(),
        },
        other => Reading::Unreadable {
            what: format!("a `{}`", format!("{other:?}").to_lowercase()),
        },
    }
}
