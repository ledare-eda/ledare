// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A message's fields as its descriptor declares them.

use buffa_descriptor::generated::descriptor::feature_set::FieldPresence;
use buffa_descriptor::generated::descriptor::field_descriptor_proto::Label;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FeatureSet, FieldDescriptorProto, FileDescriptorProto,
};
use buffa_descriptor::{DescriptorPool, FieldKind};

/// A field of a message, as its descriptor declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// Its name, `fingers`.
    pub name: String,
    /// Its number.
    pub number: u32,
    /// Its kind, as buffa reads it: singular, repeated or a map, and of what.
    pub kind: FieldKind,
    /// Whether it is required: `LEGACY_REQUIRED` by its own features or the
    /// nearest that its messages or its file set, or `required` in proto2.
    pub required: bool,
    /// Its `[default = ...]` as the descriptor writes it, an enum's value by
    /// its name, if it has one.
    pub default: Option<String>,
}

/// The fields of the message `full_name` (such as `ledare.MosfetSize`) of the
/// descriptors in `pool`, in the order that its descriptor lists them, or
/// `None` if the pool has no such message.
///
/// Two of buffa's answers are taken from the raw `FileDescriptorProto`
/// instead (proposals/done/stick.md, "The protobuf library"): whether a field
/// is marked `LEGACY_REQUIRED`, which buffa's `presence()` reports as explicit
/// for a message field, and a scalar field's `[default = ...]`, which buffa
/// reads as zero.
pub fn fields(pool: &DescriptorPool, full_name: &str) -> Option<Vec<Field>> {
    let descriptor = pool.message_by_name(full_name)?;
    let raw = raw_message(pool, full_name);
    Some(
        descriptor
            .fields()
            .iter()
            .map(|field| {
                let raw_field = raw.as_ref().and_then(|(file, chain)| {
                    let message = chain.last()?;
                    let f = message
                        .field
                        .iter()
                        .find(|f| f.number == Some(field.number() as i32))?;
                    Some((*file, chain.as_slice(), f))
                });
                Field {
                    name: field.name().to_string(),
                    number: field.number(),
                    kind: field.kind(),
                    required: raw_field.is_some_and(|(file, chain, f)| is_required(file, chain, f)),
                    default: raw_field.and_then(|(_, _, f)| f.default_value.clone()),
                }
            })
            .collect(),
    )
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

#[cfg(test)]
#[path = "fields_tests.rs"]
mod tests;
