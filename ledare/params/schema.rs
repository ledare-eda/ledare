// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Protobuf `FileDescriptorSet` loading, deduplication, conflict detection,
//! custom Ledare field-option indexing, and MessageSet extension handling.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use buffa::{DecodeOptions, ExtensionSet as _, Message as _, UnknownFieldData};
use buffa_descriptor::generated::descriptor::feature_set::FieldPresence as RawFieldPresence;
use buffa_descriptor::generated::descriptor::field_descriptor_proto::{Label, Type as ProtoType};
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FeatureSet, FieldDescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage as _};
use buffa_descriptor::{DescriptorPool, MessageIndex};

use crate::ParamError;

/// `[(ledare.variant) = true]` extension number on `google.protobuf.FieldOptions`.
pub const EXT_VARIANT: u32 = 50_000;
/// `[(ledare.at_least) = ...]` extension number on `google.protobuf.FieldOptions`.
pub const EXT_AT_LEAST: u32 = 50_001;
/// `[(ledare.at_most) = ...]` extension number on `google.protobuf.FieldOptions`.
pub const EXT_AT_MOST: u32 = 50_002;
/// `[(ledare.dimension) = "..."]` extension number on `google.protobuf.FieldOptions`.
pub const EXT_DIMENSION: u32 = 50_003;

/// Trusted build decode options without the untrusted-input element-memory cap.
#[must_use]
pub fn decode_options() -> DecodeOptions {
    DecodeOptions::new().with_element_memory_limit(usize::MAX)
}

/// Metadata extracted from raw `FileDescriptorProto`s for one declared field
/// or extension.
#[derive(Clone, Debug, Default)]
pub struct FieldMeta {
    /// Whether the field is required (`LEGACY_REQUIRED` or proto2 `required`).
    pub required: bool,
    /// Declared proto `[default = ...]` literal text, if any.
    pub default_text: Option<String>,
    /// `[(ledare.variant) = true]`.
    pub variant_api: bool,
    /// `[(ledare.dimension) = "..."]`, `None` when the option is absent.
    pub dimension: Option<String>,
    /// `[(ledare.at_least) = ...]`.
    pub at_least: Option<f64>,
    /// `[(ledare.at_most) = ...]`.
    pub at_most: Option<f64>,
}

/// Metadata for one extension targeting a `message_set_wire_format = true`
/// message.
#[derive(Clone, Debug)]
pub struct MessageSetExtInfo {
    /// Extension `type_id` / field number (valid up to `i32::MAX` for MessageSets).
    pub number: u32,
    /// Full name of the extended MessageSet message (no leading dot).
    pub extendee: String,
    /// Full proto name of the extension declaration.
    pub full_name: String,
    /// Bracketed full name key `"[pkg.ext]"`.
    pub bracketed_name: String,
    /// Full proto name of the payload message type (no leading dot).
    pub message_full_name: String,
    /// Pool [`MessageIndex`] of the payload message type.
    pub message_idx: MessageIndex,
    /// Extracted Ledare field metadata on the extension declaration.
    pub meta: FieldMeta,
}

/// Compiled [`DescriptorPool`] paired with raw field metadata, message defining
/// files, and MessageSet extension tables.
#[derive(Debug)]
pub struct Schema {
    pool: Arc<DescriptorPool>,
    field_meta: HashMap<(MessageIndex, u32), FieldMeta>,
    msg_files: HashMap<MessageIndex, String>,
    message_sets: HashSet<MessageIndex>,
    messageset_exts: HashMap<MessageIndex, Vec<MessageSetExtInfo>>,
}

impl Schema {
    /// Builds a [`Schema`] from one or more serialized `FileDescriptorSet` byte
    /// blobs.
    ///
    /// Deduplicates identical `FileDescriptorProto` definitions by file name
    /// (ignoring `source_code_info`) and refuses conflicting definitions for
    /// the same file name.
    pub fn from_descriptor_sets(sets: &[&[u8]]) -> Result<Self, ParamError> {
        let opts = decode_options();
        let mut raw_files: BTreeMap<String, FileDescriptorProto> = BTreeMap::new();
        let mut fingerprints: HashMap<String, Vec<u8>> = HashMap::new();

        for &bytes in sets {
            let fds = opts
                .decode_from_slice::<FileDescriptorSet>(bytes)
                .map_err(|e| ParamError::new(format!("decoding FileDescriptorSet: {e}")))?;
            for fp in fds.file {
                let name = fp.name.clone().unwrap_or_default();
                let fingerprint = file_fingerprint(&fp);
                if let Some(existing_fp) = fingerprints.get(&name) {
                    if existing_fp != &fingerprint {
                        return Err(ParamError::new(format!(
                            "descriptor set defines {name:?} differently from an earlier descriptor set"
                        )));
                    }
                    continue;
                }
                fingerprints.insert(name.clone(), fingerprint);
                raw_files.insert(name, fp);
            }
        }

        let ordered = topo_sort_files(&raw_files);
        let message_set_names = collect_message_sets(&ordered);
        let raw_ms_exts = collect_raw_messageset_exts(&ordered, &message_set_names);

        let mut raw_field_meta: HashMap<(String, u32), FieldMeta> = HashMap::new();
        let mut raw_msg_files: HashMap<String, String> = HashMap::new();
        for fp in &ordered {
            index_file(fp, &mut raw_field_meta, &mut raw_msg_files);
        }

        let pool_files = strip_messageset_extensions(&ordered, &message_set_names);
        let fds = FileDescriptorSet {
            file: pool_files,
            ..Default::default()
        };
        let pool = DescriptorPool::new(fds)
            .map_err(|e| ParamError::new(format!("building descriptor pool: {e}")))?;

        let mut field_meta: HashMap<(MessageIndex, u32), FieldMeta> =
            HashMap::with_capacity(raw_field_meta.len());
        for ((msg_name, number), meta) in raw_field_meta {
            if let Some(idx) = pool.message_index(&msg_name) {
                field_meta.insert((idx, number), meta);
            }
        }

        let mut msg_files: HashMap<MessageIndex, String> =
            HashMap::with_capacity(raw_msg_files.len());
        for (msg_name, fname) in raw_msg_files {
            if let Some(idx) = pool.message_index(&msg_name) {
                msg_files.insert(idx, fname);
            }
        }

        let mut message_sets: HashSet<MessageIndex> = HashSet::new();
        for name in &message_set_names {
            if let Some(idx) = pool.message_index(name) {
                message_sets.insert(idx);
            }
        }

        let mut messageset_exts: HashMap<MessageIndex, Vec<MessageSetExtInfo>> = HashMap::new();
        let mut seen_ms_ext_names: HashSet<String> = HashSet::new();
        let mut seen_ms_ext_numbers: HashSet<(MessageIndex, u32)> = HashSet::new();
        for raw in raw_ms_exts {
            if !raw.is_message || raw.is_repeated {
                return Err(ParamError::new(format!(
                    "building descriptor pool: MessageSet extension {} on {} must be an optional message",
                    raw.full_name, raw.extendee
                )));
            }
            let number = u32::try_from(raw.raw_number)
                .ok()
                .filter(|&n| n >= 1)
                .ok_or_else(|| {
                    ParamError::new(format!(
                        "building descriptor pool: MessageSet extension {} has invalid field number {}",
                        raw.full_name, raw.raw_number
                    ))
                })?;
            let extendee_idx = pool.message_index(&raw.extendee).ok_or_else(|| {
                ParamError::new(format!(
                    "building descriptor pool: unresolved MessageSet extendee {:?} on {}",
                    raw.extendee, raw.full_name
                ))
            })?;
            if !pool.message(extendee_idx).in_extension_range(number) {
                return Err(ParamError::new(format!(
                    "building descriptor pool: MessageSet extension {} number {number} outside {} extension ranges",
                    raw.full_name, raw.extendee
                )));
            }
            let message_idx = pool.message_index(&raw.message_full_name).ok_or_else(|| {
                ParamError::new(format!(
                    "building descriptor pool: unresolved MessageSet payload type {:?} on {}",
                    raw.message_full_name, raw.full_name
                ))
            })?;
            if !seen_ms_ext_names.insert(raw.full_name.clone()) {
                return Err(ParamError::new(format!(
                    "building descriptor pool: duplicate MessageSet extension {:?}",
                    raw.full_name
                )));
            }
            if !seen_ms_ext_numbers.insert((extendee_idx, number)) {
                return Err(ParamError::new(format!(
                    "building descriptor pool: more than one extension claims field number {number} on {}",
                    raw.extendee
                )));
            }
            let bracketed_name = format!("[{}]", raw.full_name);
            messageset_exts
                .entry(extendee_idx)
                .or_default()
                .push(MessageSetExtInfo {
                    number,
                    extendee: raw.extendee,
                    full_name: raw.full_name,
                    bracketed_name,
                    message_full_name: raw.message_full_name,
                    message_idx,
                    meta: raw.meta,
                });
        }
        for exts in messageset_exts.values_mut() {
            exts.sort_by_key(|e| e.number);
        }

        Ok(Self {
            pool: Arc::new(pool),
            field_meta,
            msg_files,
            message_sets,
            messageset_exts,
        })
    }

    /// Underlying linked [`DescriptorPool`].
    #[must_use]
    pub fn pool(&self) -> &Arc<DescriptorPool> {
        &self.pool
    }

    /// Resolves `full_name` to its [`MessageIndex`].
    pub fn message_index(&self, full_name: &str) -> Result<MessageIndex, ParamError> {
        self.pool.message_index(full_name).ok_or_else(|| {
            ParamError::new(format!("no message {full_name} in the descriptor sets"))
        })
    }

    /// Creates an empty [`DynamicMessage`] for `full_name`.
    pub fn empty_message(&self, full_name: &str) -> Result<DynamicMessage, ParamError> {
        let idx = self.message_index(full_name)?;
        Ok(DynamicMessage::new(Arc::clone(&self.pool), idx))
    }

    /// Decodes binary protobuf wire bytes for `full_name`.
    pub fn decode_message(
        &self,
        full_name: &str,
        bytes: &[u8],
    ) -> Result<DynamicMessage, ParamError> {
        let idx = self.message_index(full_name)?;
        DynamicMessage::decode_with_options(Arc::clone(&self.pool), idx, bytes, &decode_options())
            .map_err(|e| ParamError::new(format!("decoding {full_name}: {e}")))
    }

    /// Field metadata for declared field or extension `(msg_idx, field_number)`.
    #[must_use]
    pub fn field_meta(&self, msg_idx: MessageIndex, number: u32) -> Option<&FieldMeta> {
        self.field_meta.get(&(msg_idx, number))
    }

    /// Defining `.proto` file name for `msg_idx`.
    #[must_use]
    pub fn file_name_for_message(&self, msg_idx: MessageIndex) -> &str {
        if let Some(name) = self.msg_files.get(&msg_idx) {
            return name.as_str();
        }
        let full_name = self.pool.message(msg_idx).full_name();
        self.pool
            .file_containing_symbol(full_name)
            .and_then(|f| f.name.as_deref())
            .unwrap_or("")
    }

    /// True when `msg_idx` declares `option message_set_wire_format = true`.
    #[must_use]
    pub fn is_message_set(&self, msg_idx: MessageIndex) -> bool {
        self.message_sets.contains(&msg_idx)
    }

    /// Registered MessageSet extensions on `msg_idx`, sorted by `number`.
    #[must_use]
    pub fn messageset_extensions_of(&self, msg_idx: MessageIndex) -> &[MessageSetExtInfo] {
        self.messageset_exts
            .get(&msg_idx)
            .map_or(&[], Vec::as_slice)
    }

    /// Decodes every known MessageSet extension present in `msg`'s wire-format
    /// `Item` groups (field 1 `{ type_id = 2; message = 3; }`), returning
    /// `(ext_info, payload)` pairs sorted by ascending `number`.
    pub fn decode_messageset_extensions<'a>(
        &'a self,
        msg: &DynamicMessage,
    ) -> Result<Vec<(&'a MessageSetExtInfo, DynamicMessage)>, ParamError> {
        let msg_idx = msg.message_index();
        if !self.is_message_set(msg_idx) {
            return Ok(Vec::new());
        }
        let exts = self.messageset_extensions_of(msg_idx);
        if exts.is_empty() {
            return Ok(Vec::new());
        }

        let opts = decode_options();
        let mut decoded: BTreeMap<u32, DynamicMessage> = BTreeMap::new();
        for uf in msg.unknown_fields().iter() {
            let (type_id, payload) = match Self::classify_messageset_group(uf) {
                MessageSetGroup::Complete { type_id, payload } => (type_id, payload),
                MessageSetGroup::Incomplete => continue,
                MessageSetGroup::Other => {
                    // Protobuf also accepts direct length-delimited wire
                    // encoding (`tag = (type_id << 3) | 2`) for known
                    // MessageSet extensions on the wire.
                    let UnknownFieldData::LengthDelimited(bytes) = &uf.data else {
                        continue;
                    };
                    (uf.number, bytes.as_slice())
                }
            };
            let Ok(pos) = exts.binary_search_by_key(&type_id, |e| e.number) else {
                continue;
            };
            let ext = &exts[pos];
            let entry = decoded
                .entry(type_id)
                .or_insert_with(|| DynamicMessage::new(Arc::clone(&self.pool), ext.message_idx));
            entry.merge_with_options(payload, &opts).map_err(|e| {
                ParamError::new(format!(
                    "decoding MessageSet extension {} on {}: {e}",
                    ext.bracketed_name,
                    msg.message_descriptor().full_name()
                ))
            })?;
        }

        let mut out = Vec::with_capacity(decoded.len());
        for ext in exts {
            if let Some(sub) = decoded.remove(&ext.number) {
                out.push((ext, sub));
            }
        }
        Ok(out)
    }

    /// Classifies an unknown field on a MessageSet message according to C++
    /// protobuf `ExtensionSet::ParseMessageSetItemTmpl`: a `MessageSet` `Item`
    /// group (`number == 1`) only takes effect when both a non-zero low-32-bit
    /// `type_id` (tag 2) and a `message` payload (tag 3, possibly empty)
    /// appear; groups missing either field are ignored without inventing
    /// extension presence.
    #[must_use]
    pub fn classify_messageset_group(uf: &buffa::UnknownField) -> MessageSetGroup<'_> {
        if uf.number != 1 {
            return MessageSetGroup::Other;
        }
        let UnknownFieldData::Group(item_fields) = &uf.data else {
            return MessageSetGroup::Other;
        };
        let mut type_id: Option<u32> = None;
        let mut payload: Option<&[u8]> = None;
        for item in item_fields.iter() {
            match (item.number, &item.data) {
                (2, UnknownFieldData::Varint(v)) if type_id.is_none() => {
                    // C++ protobuf truncates `type_id` varints to the low 32
                    // bits (`static_cast<uint32_t>(tmp)`) before checking != 0.
                    let id = *v as u32;
                    if id != 0 {
                        type_id = Some(id);
                    }
                }
                (3, UnknownFieldData::LengthDelimited(bytes)) if payload.is_none() => {
                    payload = Some(bytes.as_slice());
                }
                _ => {}
            }
            if type_id.is_some() && payload.is_some() {
                break;
            }
        }
        match (type_id, payload) {
            (Some(type_id), Some(payload)) => MessageSetGroup::Complete { type_id, payload },
            _ => MessageSetGroup::Incomplete,
        }
    }

    /// Returns all unknown fields of a MessageSet message that do NOT correspond
    /// to known MessageSet extensions (nor incomplete MessageSet `Item` groups),
    /// preserving exact original insertion order and multiplicity (e.g. unknown
    /// `type_id`s `200, 150, 200` remain three separate items in that order).
    #[must_use]
    pub fn preserved_messageset_unknowns(&self, msg: &DynamicMessage) -> Vec<buffa::UnknownField> {
        let exts = self.messageset_extensions_of(msg.message_index());
        let mut preserved = Vec::new();
        for uf in msg.unknown_fields().iter() {
            match Self::classify_messageset_group(uf) {
                MessageSetGroup::Complete { type_id, .. }
                    if exts.binary_search_by_key(&type_id, |e| e.number).is_ok() =>
                {
                    continue;
                }
                MessageSetGroup::Incomplete => continue,
                MessageSetGroup::Other
                    if matches!(uf.data, UnknownFieldData::LengthDelimited(_))
                        && exts.binary_search_by_key(&uf.number, |e| e.number).is_ok() =>
                {
                    continue;
                }
                MessageSetGroup::Complete { .. } | MessageSetGroup::Other => {
                    preserved.push(uf.clone());
                }
            }
        }
        preserved
    }
}

/// Classification of an unknown field encountered on a MessageSet message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageSetGroup<'a> {
    /// Complete `Item` group with both non-zero `type_id` (tag 2) and `message`
    /// payload (tag 3, which may be explicitly zero-length `&[]`).
    Complete { type_id: u32, payload: &'a [u8] },
    /// `Item` group (`number == 1`) missing either `type_id` or `message`.
    Incomplete,
    /// Non-`Item` unknown field.
    Other,
}

fn file_fingerprint(file_proto: &FileDescriptorProto) -> Vec<u8> {
    if !file_proto.source_code_info.is_set() {
        return file_proto.encode_to_vec();
    }
    let mut copy = file_proto.clone();
    copy.source_code_info = Default::default();
    copy.encode_to_vec()
}

fn join_scope(scope: &str, name: &str) -> String {
    if scope.is_empty() {
        name.to_owned()
    } else {
        format!("{scope}.{name}")
    }
}

fn topo_sort_files(files: &BTreeMap<String, FileDescriptorProto>) -> Vec<FileDescriptorProto> {
    let mut visited = HashSet::new();
    let mut ordered = Vec::with_capacity(files.len());

    fn visit(
        name: &str,
        files: &BTreeMap<String, FileDescriptorProto>,
        visited: &mut HashSet<String>,
        ordered: &mut Vec<FileDescriptorProto>,
    ) {
        if visited.contains(name) {
            return;
        }
        let Some(fp) = files.get(name) else {
            return;
        };
        visited.insert(name.to_owned());
        for dep in &fp.dependency {
            visit(dep, files, visited, ordered);
        }
        ordered.push(fp.clone());
    }

    for name in files.keys() {
        visit(name, files, &mut visited, &mut ordered);
    }
    ordered
}

fn decode_field_options(
    field_proto: &FieldDescriptorProto,
) -> (bool, Option<String>, Option<f64>, Option<f64>) {
    let Some(opts) = field_proto.options.as_option() else {
        return (false, None, None, None);
    };
    let mut variant_api = false;
    let mut dimension = None;
    let mut at_least = None;
    let mut at_most = None;

    for uf in opts.unknown_fields().iter() {
        match (uf.number, &uf.data) {
            (EXT_VARIANT, UnknownFieldData::Varint(v)) => variant_api = *v != 0,
            (EXT_AT_LEAST, UnknownFieldData::Fixed64(bits)) => {
                at_least = Some(f64::from_bits(*bits));
            }
            (EXT_AT_MOST, UnknownFieldData::Fixed64(bits)) => {
                at_most = Some(f64::from_bits(*bits));
            }
            (EXT_DIMENSION, UnknownFieldData::LengthDelimited(bytes)) => {
                dimension = Some(String::from_utf8_lossy(bytes).into_owned());
            }
            _ => {}
        }
    }
    (variant_api, dimension, at_least, at_most)
}

fn is_required(
    file: &FileDescriptorProto,
    chain: &[&DescriptorProto],
    field: &FieldDescriptorProto,
) -> bool {
    if field.label == Some(Label::LABEL_REPEATED) || field.oneof_index.is_some() {
        return false;
    }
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
    own.or_else(inherited) == Some(RawFieldPresence::LEGACY_REQUIRED)
}

fn index_extension(ext: &FieldDescriptorProto, field_meta: &mut HashMap<(String, u32), FieldMeta>) {
    let extendee = ext
        .extendee
        .as_deref()
        .unwrap_or("")
        .trim_start_matches('.')
        .to_owned();
    let Some(number) = ext.number.and_then(|n| u32::try_from(n).ok()) else {
        return;
    };
    let (variant_api, dimension, at_least, at_most) = decode_field_options(ext);
    field_meta.insert(
        (extendee, number),
        FieldMeta {
            required: false,
            default_text: ext.default_value.clone(),
            variant_api,
            dimension,
            at_least,
            at_most,
        },
    );
}

fn index_file(
    file_proto: &FileDescriptorProto,
    field_meta: &mut HashMap<(String, u32), FieldMeta>,
    msg_files: &mut HashMap<String, String>,
) {
    let pkg = file_proto.package.as_deref().unwrap_or("");
    let fname = file_proto.name.as_deref().unwrap_or("");

    fn walk<'a>(
        file: &'a FileDescriptorProto,
        fname: &str,
        msg: &'a DescriptorProto,
        prefix: &str,
        chain: &mut Vec<&'a DescriptorProto>,
        field_meta: &mut HashMap<(String, u32), FieldMeta>,
        msg_files: &mut HashMap<String, String>,
    ) {
        let full_name = join_scope(prefix, msg.name.as_deref().unwrap_or(""));
        msg_files.insert(full_name.clone(), fname.to_owned());
        chain.push(msg);

        for fld in &msg.field {
            if let Some(number) = fld.number.and_then(|n| u32::try_from(n).ok()) {
                let (variant_api, dimension, at_least, at_most) = decode_field_options(fld);
                field_meta.insert(
                    (full_name.clone(), number),
                    FieldMeta {
                        required: is_required(file, chain, fld),
                        default_text: fld.default_value.clone(),
                        variant_api,
                        dimension,
                        at_least,
                        at_most,
                    },
                );
            }
        }

        for ext in &msg.extension {
            index_extension(ext, field_meta);
        }

        for nested in &msg.nested_type {
            walk(
                file, fname, nested, &full_name, chain, field_meta, msg_files,
            );
        }

        chain.pop();
    }

    let mut chain = Vec::new();
    for msg in &file_proto.message_type {
        walk(
            file_proto, fname, msg, pkg, &mut chain, field_meta, msg_files,
        );
    }
    for ext in &file_proto.extension {
        index_extension(ext, field_meta);
    }
}

struct RawMessageSetExt {
    raw_number: i32,
    extendee: String,
    full_name: String,
    message_full_name: String,
    is_message: bool,
    is_repeated: bool,
    meta: FieldMeta,
}

fn collect_message_sets(files: &[FileDescriptorProto]) -> HashSet<String> {
    fn walk(msg: &DescriptorProto, prefix: &str, out: &mut HashSet<String>) {
        let full_name = join_scope(prefix, msg.name.as_deref().unwrap_or(""));
        if msg
            .options
            .as_option()
            .and_then(|o| o.message_set_wire_format)
            == Some(true)
        {
            out.insert(full_name.clone());
        }
        for nested in &msg.nested_type {
            walk(nested, &full_name, out);
        }
    }

    let mut out = HashSet::new();
    for file in files {
        let pkg = file.package.as_deref().unwrap_or("");
        for msg in &file.message_type {
            walk(msg, pkg, &mut out);
        }
    }
    out
}

fn collect_raw_messageset_exts(
    files: &[FileDescriptorProto],
    message_sets: &HashSet<String>,
) -> Vec<RawMessageSetExt> {
    fn record(
        ext: &FieldDescriptorProto,
        scope: &str,
        message_sets: &HashSet<String>,
        out: &mut Vec<RawMessageSetExt>,
    ) {
        let extendee = ext
            .extendee
            .as_deref()
            .unwrap_or("")
            .trim_start_matches('.')
            .to_owned();
        if !message_sets.contains(&extendee) {
            return;
        }
        let full_name = join_scope(scope, ext.name.as_deref().unwrap_or(""));
        let message_full_name = ext
            .type_name
            .as_deref()
            .unwrap_or("")
            .trim_start_matches('.')
            .to_owned();
        let (variant_api, dimension, at_least, at_most) = decode_field_options(ext);
        out.push(RawMessageSetExt {
            raw_number: ext.number.unwrap_or(0),
            extendee,
            full_name,
            message_full_name,
            is_message: ext.r#type == Some(ProtoType::TYPE_MESSAGE),
            is_repeated: ext.label == Some(Label::LABEL_REPEATED),
            meta: FieldMeta {
                required: false,
                default_text: ext.default_value.clone(),
                variant_api,
                dimension,
                at_least,
                at_most,
            },
        });
    }

    fn walk_msg(
        msg: &DescriptorProto,
        prefix: &str,
        message_sets: &HashSet<String>,
        out: &mut Vec<RawMessageSetExt>,
    ) {
        let full_name = join_scope(prefix, msg.name.as_deref().unwrap_or(""));
        for ext in &msg.extension {
            record(ext, &full_name, message_sets, out);
        }
        for nested in &msg.nested_type {
            walk_msg(nested, &full_name, message_sets, out);
        }
    }

    let mut out = Vec::new();
    for file in files {
        let pkg = file.package.as_deref().unwrap_or("");
        for ext in &file.extension {
            record(ext, pkg, message_sets, &mut out);
        }
        for msg in &file.message_type {
            walk_msg(msg, pkg, message_sets, &mut out);
        }
    }
    out
}

fn strip_messageset_extensions_in_msg(msg: &mut DescriptorProto, message_sets: &HashSet<String>) {
    msg.extension.retain(|ext| {
        let extendee = ext
            .extendee
            .as_deref()
            .unwrap_or("")
            .trim_start_matches('.');
        !message_sets.contains(extendee)
    });
    for nested in &mut msg.nested_type {
        strip_messageset_extensions_in_msg(nested, message_sets);
    }
}

fn strip_messageset_extensions(
    files: &[FileDescriptorProto],
    message_sets: &HashSet<String>,
) -> Vec<FileDescriptorProto> {
    if message_sets.is_empty() {
        return files.to_vec();
    }
    files
        .iter()
        .map(|f| {
            let mut copy = f.clone();
            copy.extension.retain(|ext| {
                let extendee = ext
                    .extendee
                    .as_deref()
                    .unwrap_or("")
                    .trim_start_matches('.');
                !message_sets.contains(extendee)
            });
            for msg in &mut copy.message_type {
                strip_messageset_extensions_in_msg(msg, message_sets);
            }
            copy
        })
        .collect()
}
