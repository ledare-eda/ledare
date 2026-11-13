//! The `Schema`: what a block's formulas read, `p()`'s fields and `pdk()`'s
//! values, from its parameters' descriptor and its PDKs.

use std::collections::BTreeMap;

use buffa_descriptor::generated::descriptor::feature_set::FieldPresence;
use buffa_descriptor::generated::descriptor::field_descriptor_proto::Label;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FeatureSet, FieldDescriptorProto, FileDescriptorProto,
};
use buffa_descriptor::{DescriptorPool, FieldKind, ScalarType, SingularKind};

use crate::diagnostic::Diagnostic;
use crate::document::Span;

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

/// The parameters' field types and the block's PDKs, which type a stick
/// diagram's formulas at reading (stick_format.md, "Typing from the
/// parameters' descriptor").
#[derive(Clone, Debug, PartialEq)]
pub struct Schema {
    /// The messages that `p()` reaches, the parameters message first.
    messages: Vec<MessageSchema>,
    /// The PDKs, sorted by name.
    pdks: Vec<Pdk>,
}

/// A message's fields, by name.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MessageSchema {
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
pub(crate) enum Reading {
    /// `int32`, `int64` or `uint32`: an `Int`, `default` where unset.
    Int { default: i64 },
    /// `bool`: a `Bool`.
    Bool { default: bool },
    /// `string`: a `Str`.
    Str { default: String },
    /// An enum: the string type of its values' names in lower case, in the
    /// order that the descriptor lists them.
    Enum {
        values: Vec<String>,
        default: String,
    },
    /// `ledare.Length`: an `Int`, in nm, or an `Int?` where it may be unset.
    Length { required: bool },
    /// `repeated ledare.EdgePin`: `Pins`.
    Pins,
    /// Another message, whose fields a further `.field` reads, of
    /// [`Schema`]'s messages at `index`.
    Message { index: usize, required: bool },
    /// A field that a formula can't read: `what` it is.
    Unreadable { what: String },
}

const LENGTH: &str = "ledare.Length";
const EDGE_PIN: &str = "ledare.EdgePin";
/// A ratio, which a formula can't read (stick_format.md, "Typing from the
/// parameters' descriptor"), though its fields are integers.
const RATIO: &str = "ledare.Ratio";

impl Schema {
    /// The schema of the parameters message `parameters` (its full name, such
    /// as `ic.blocks.ota.OtaParameters`) of the descriptors in `pool`, for a
    /// block on `pdks`, the PDKs that its parameters files are keyed by.
    ///
    /// Two of buffa's answers are taken from the raw `FileDescriptorProto`
    /// instead (proposals/done/stick.md, "The protobuf library"): whether a
    /// message field is marked `LEGACY_REQUIRED`, which buffa's `presence()`
    /// reports as explicit, and a scalar field's `[default = ...]`.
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
        let mut builder = Builder {
            pool,
            indices: BTreeMap::new(),
            messages: Vec::new(),
        };
        builder.message(parameters);
        Ok(Schema {
            messages: builder.messages,
            pdks: sorted,
        })
    }

    /// The full name of the parameters message.
    pub fn parameters(&self) -> &str {
        &self.messages[0].full_name
    }

    /// The block's PDKs, sorted by name.
    pub fn pdks(&self) -> &[Pdk] {
        &self.pdks
    }

    /// The parameters message's index.
    pub(crate) fn root(&self) -> usize {
        0
    }

    /// The message at `index`.
    pub(crate) fn message(&self, index: usize) -> &MessageSchema {
        &self.messages[index]
    }

    /// A schema of no fields and no PDKs, which types nothing: what the
    /// formatter reads with, as it types no formula.
    pub(crate) fn empty() -> Schema {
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
        let descriptor = pool
            .message_by_name(full_name)
            .expect("the pool links every message that a field names");
        let raw = raw_message(pool, full_name);
        let mut fields = BTreeMap::new();
        for field in descriptor.fields() {
            let raw_field = raw.as_ref().and_then(|(file, chain)| {
                let message = chain.last()?;
                let f = message
                    .field
                    .iter()
                    .find(|f| f.number == Some(field.number() as i32))?;
                Some((*file, chain.as_slice(), f))
            });
            let required = raw_field.is_some_and(|(file, chain, f)| is_required(file, chain, f));
            let default = raw_field.and_then(|(_, _, f)| f.default_value.clone());
            let reading = match field.kind() {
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
            fields.insert(field.name().to_string(), reading);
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

/// The file that defines `full_name`, and the chain of messages from the
/// file's top level to it.
fn raw_message<'a>(
    pool: &'a DescriptorPool,
    full_name: &str,
) -> Option<(&'a FileDescriptorProto, Vec<&'a DescriptorProto>)> {
    let file = pool.file_containing_symbol(full_name)?;
    let package = file.package.as_deref().unwrap_or("");
    let relative = if package.is_empty() {
        full_name
    } else {
        full_name.strip_prefix(package)?.strip_prefix('.')?
    };
    let mut chain: Vec<&DescriptorProto> = Vec::new();
    for name in relative.split('.') {
        let candidates = match chain.last() {
            Some(parent) => &parent.nested_type,
            None => &file.message_type,
        };
        chain.push(
            candidates
                .iter()
                .find(|m| m.name.as_deref() == Some(name))?,
        );
    }
    Some((file, chain))
}

/// Whether a field is required: `LEGACY_REQUIRED` by its own features or the
/// nearest that its messages or its file set, or `required` in proto2.
fn is_required(
    file: &FileDescriptorProto,
    chain: &[&DescriptorProto],
    field: &FieldDescriptorProto,
) -> bool {
    if field.label == Some(Label::LABEL_REQUIRED) {
        return true;
    }
    let presence = |features: Option<&FeatureSet>| features.and_then(|f| f.field_presence);
    let own = field
        .options
        .as_option()
        .and_then(|options| presence(options.features.as_option()));
    let inherited = || {
        chain
            .iter()
            .rev()
            .find_map(|message| {
                message
                    .options
                    .as_option()
                    .and_then(|options| presence(options.features.as_option()))
            })
            .or_else(|| {
                file.options
                    .as_option()
                    .and_then(|options| presence(options.features.as_option()))
            })
    };
    own.or_else(inherited) == Some(FieldPresence::LEGACY_REQUIRED)
}
