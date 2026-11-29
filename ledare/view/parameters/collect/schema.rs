// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Protobuf schema loading, compatibility isolation, `protoc` docstring
//! extraction, and field-option metadata indexing.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use buffa::{DecodeOptions, ExtensionSet as _, Message as _, UnknownFieldData};
use buffa_descriptor::generated::descriptor::field_descriptor_proto::{Label, Type as ProtoType};
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, EnumDescriptorProto, FieldDescriptorProto, FileDescriptorProto,
    FileDescriptorSet,
};
use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage as _};
use buffa_descriptor::{DescriptorPool, ExtensionDescriptor, FieldDescriptor, MessageIndex};

// Custom FieldOptions extension numbers from `ledare/parameters.proto` and
// `ledare/quantity/quantity.proto`.
const EXT_VARIANT: u32 = 50_000;
const EXT_AT_LEAST: u32 = 50_001;
const EXT_AT_MOST: u32 = 50_002;
const EXT_DIMENSION: u32 = 50_003;

static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Trusted build decode options without the untrusted-input element-memory cap.
#[must_use]
pub fn decode_options() -> DecodeOptions {
    DecodeOptions::new().with_element_memory_limit(usize::MAX)
}

/// Reference to either a declared message field or a registered extension.
#[derive(Clone, Copy, Debug)]
pub enum FieldRef<'a> {
    /// A field declared directly on the message.
    Declared(&'a FieldDescriptor),
    /// An extension registered on the message.
    Extension(&'a ExtensionDescriptor),
}

impl<'a> FieldRef<'a> {
    /// Underlying [`FieldDescriptor`] accepted by `ReflectMessage` accessors.
    #[must_use]
    pub fn descriptor(self) -> &'a FieldDescriptor {
        match self {
            Self::Declared(fd) => fd,
            Self::Extension(ext) => ext.field(),
        }
    }

    /// True when this refers to an extension.
    #[must_use]
    pub fn is_extension(self) -> bool {
        matches!(self, Self::Extension(_))
    }

    /// Canonical field display name and path segment: `"[pkg.ext]"` for
    /// extensions, `field.name()` for declared fields.
    #[must_use]
    pub fn key(self) -> &'a str {
        match self {
            Self::Declared(fd) => fd.name(),
            Self::Extension(ext) => ext.json_key(),
        }
    }
}

/// Canonical display label for a field visited via `DynamicMessage::for_each_set`:
/// `fd.name()` for declared fields and `"[pkg.ext]"` for extensions.
#[must_use]
pub fn field_display_label<'a>(msg: &'a DynamicMessage, fd: &'a FieldDescriptor) -> &'a str {
    if msg
        .message_descriptor()
        .field(fd.number())
        .is_some_and(|declared| std::ptr::eq(declared, fd))
    {
        fd.name()
    } else if let Some(ext) = msg.pool().extension_for(msg.message_index(), fd.number()) {
        ext.json_key()
    } else {
        fd.name()
    }
}

/// Metadata extracted from raw `FileDescriptorProto` and `SourceCodeInfo` for
/// one declared field or extension.
#[derive(Clone, Debug, Default)]
pub struct FieldMeta {
    /// Whether the field is required (`LEGACY_REQUIRED` or proto2 `required`).
    pub required: bool,
    /// Declared proto `[default = ...]` literal text, if any.
    pub default_text: Option<String>,
    /// `[(ledare.variant) = true]`.
    pub variant_api: bool,
    /// `[(ledare.dimension) = "..."]`.
    pub dimension: String,
    /// `[(ledare.at_least) = ...]`.
    pub at_least: Option<f64>,
    /// `[(ledare.at_most) = ...]`.
    pub at_most: Option<f64>,
    /// Cleaned `.proto` docstring.
    pub doc: String,
}

/// One self-consistent schema closure inspected from its descriptor sets.
#[derive(Clone, Debug)]
pub struct ParsedSchema {
    /// Descriptor set files in this closure.
    pub descriptor_sets: Vec<PathBuf>,
    /// Ordered `-I` roots (most-specific first, `"."` last).
    pub proto_roots: Vec<String>,
    /// Normalized `.proto` import paths.
    pub proto_files: Vec<String>,
    /// Canonical `FileDescriptorProto` bytes per file, ignoring `source_code_info`.
    pub fingerprints: BTreeMap<String, Vec<u8>>,
    /// `{full_message_name: file_name}`.
    pub messages: BTreeMap<String, String>,
    /// `{symbol_key: file_name}` for all globally scoped symbols.
    pub symbols: BTreeMap<String, String>,
    /// Dotted package prefixes declared by files in this closure.
    pub packages: BTreeSet<String>,
    /// Resolved on-disk paths for `.proto` inputs that exist under `proto_roots`.
    pub resolved_files: BTreeMap<String, PathBuf>,
}

/// Metadata for one extension targeting a `message_set_wire_format = true`
/// message.
///
/// Handled alongside [`DescriptorPool`] because `buffa-descriptor` enforces
/// the standard `MAX_FIELD_NUMBER` (`2^29 - 1`) ceiling on registered
/// extensions and leaves MessageSet `Item` groups (wire field 1) in
/// `unknown_fields`.
#[derive(Clone, Debug)]
pub struct MessageSetExtInfo {
    /// Extension `type_id` / field number (valid up to `i32::MAX` for MessageSets).
    pub number: u32,
    /// Full name of the extended MessageSet message (no leading dot).
    pub extendee: String,
    /// Full proto name of the extension declaration (e.g. `pkg.Payload.message_set_extension`).
    pub full_name: String,
    /// Canonical textproto key (`"[pkg.Payload]"` when declared inside its own
    /// payload type and unique for `(extendee, payload_type)`, else `"[full_name]"`).
    pub display_key: String,
    /// Alternate lookup key (`Some("[full_name]")` when `display_key` uses the
    /// short MessageSet type-name form).
    pub alt_key: Option<String>,
    /// Full proto name of the payload message type (no leading dot).
    pub message_full_name: String,
    /// Pool [`MessageIndex`] of the payload message type.
    pub message_idx: MessageIndex,
}

/// Compiled [`DescriptorPool`] paired with raw descriptor metadata, MessageSet
/// extension tables, and `.proto` docstrings.
#[derive(Debug)]
pub struct SchemaIndex {
    pool: Arc<DescriptorPool>,
    msg_docs: HashMap<String, String>,
    field_meta: HashMap<(String, String), FieldMeta>,
    msg_files: HashMap<String, String>,
    message_sets: HashSet<String>,
    messageset_exts: HashMap<String, Vec<MessageSetExtInfo>>,
}

impl SchemaIndex {
    /// The linked descriptor pool.
    #[must_use]
    pub fn pool(&self) -> &Arc<DescriptorPool> {
        &self.pool
    }

    /// True when `msg_full_name` declares `option message_set_wire_format = true`.
    #[must_use]
    pub fn is_message_set(&self, msg_full_name: &str) -> bool {
        self.message_sets.contains(msg_full_name)
    }

    /// All registered MessageSet extensions on `msg_full_name`, sorted by
    /// `(number, display_key)`.
    #[must_use]
    pub fn messageset_extensions_of(&self, msg_full_name: &str) -> &[MessageSetExtInfo] {
        self.messageset_exts
            .get(msg_full_name)
            .map_or(&[], Vec::as_slice)
    }

    /// Resolves a bracketed MessageSet extension segment (either canonical
    /// `"[pkg.Payload]"` or full `"[pkg.Payload.message_set_extension]"`) on
    /// `msg_full_name`.
    #[must_use]
    pub fn lookup_messageset_extension(
        &self,
        msg_full_name: &str,
        seg: &str,
    ) -> Option<&MessageSetExtInfo> {
        self.messageset_extensions_of(msg_full_name)
            .iter()
            .find(|ext| ext.display_key == seg || ext.alt_key.as_deref() == Some(seg))
    }

    /// Decodes every known MessageSet extension present in `msg`'s wire-format
    /// `Item` groups (field 1 `{ type_id = 2; message = 3; }`), returning
    /// `(ext_info, payload)` pairs sorted by `(number, display_key)`.
    pub fn decode_messageset_extensions<'a>(
        &'a self,
        msg: &DynamicMessage,
    ) -> Result<Vec<(&'a MessageSetExtInfo, DynamicMessage)>, String> {
        let full_name = msg.message_descriptor().full_name();
        if !self.message_sets.contains(full_name) {
            return Ok(Vec::new());
        }
        let Some(exts) = self.messageset_exts.get(full_name) else {
            return Ok(Vec::new());
        };
        if exts.is_empty() {
            return Ok(Vec::new());
        }

        let opts = decode_options();
        let mut decoded: BTreeMap<u32, DynamicMessage> = BTreeMap::new();
        for uf in msg.unknown_fields().iter() {
            if uf.number != 1 {
                continue;
            }
            let UnknownFieldData::Group(item_fields) = &uf.data else {
                continue;
            };
            let mut type_id: Option<u32> = None;
            let mut payloads: Vec<&[u8]> = Vec::new();
            for item in item_fields.iter() {
                match (item.number, &item.data) {
                    (2, UnknownFieldData::Varint(v)) => {
                        if let Ok(id) = u32::try_from(*v) {
                            type_id = Some(id);
                        }
                    }
                    (3, UnknownFieldData::LengthDelimited(bytes)) => {
                        payloads.push(bytes.as_slice());
                    }
                    _ => {}
                }
            }
            let Some(id) = type_id else {
                continue;
            };
            if payloads.is_empty() {
                continue;
            }
            let Ok(pos) = exts.binary_search_by_key(&id, |e| e.number) else {
                continue;
            };
            let ext = &exts[pos];
            let entry = decoded
                .entry(id)
                .or_insert_with(|| DynamicMessage::new(Arc::clone(&self.pool), ext.message_idx));
            for bytes in payloads {
                entry.merge_with_options(bytes, &opts).map_err(|e| {
                    format!(
                        "decoding MessageSet extension {} on {full_name}: {e}",
                        ext.display_key
                    )
                })?;
            }
        }

        let mut out = Vec::with_capacity(decoded.len());
        for ext in exts {
            if let Some(sub) = decoded.remove(&ext.number) {
                out.push((ext, sub));
            }
        }
        Ok(out)
    }

    /// Decodes binary protobuf wire `bytes` for message `full_name`.
    pub fn decode_message(&self, full_name: &str, bytes: &[u8]) -> Result<DynamicMessage, String> {
        let idx = self.message_index(full_name)?;
        DynamicMessage::decode_with_options(Arc::clone(&self.pool), idx, bytes, &decode_options())
            .map_err(|e| format!("decoding {full_name}: {e}"))
    }

    /// Creates an empty [`DynamicMessage`] for `full_name`.
    pub fn empty_message(&self, full_name: &str) -> Result<DynamicMessage, String> {
        let idx = self.message_index(full_name)?;
        Ok(DynamicMessage::new(Arc::clone(&self.pool), idx))
    }

    /// Looks up the pool index for `full_name`.
    pub fn message_index(&self, full_name: &str) -> Result<MessageIndex, String> {
        self.pool
            .message_index(full_name)
            .ok_or_else(|| format!("message type {full_name:?} not found in descriptor pool"))
    }

    /// Message-level docstring for `full_name`, or `""` when undocumented.
    #[must_use]
    pub fn msg_doc(&self, full_name: &str) -> &str {
        self.msg_docs.get(full_name).map_or("", String::as_str)
    }

    /// Metadata for `(msg_full_name, display_name)`.
    #[must_use]
    pub fn field_meta(&self, msg_full_name: &str, display_name: &str) -> Option<&FieldMeta> {
        self.field_meta
            .get(&(msg_full_name.to_owned(), display_name.to_owned()))
    }

    /// Source `.proto` file name declaring `full_name`.
    #[must_use]
    pub fn file_name_for_message(&self, full_name: &str) -> &str {
        if let Some(name) = self.msg_files.get(full_name) {
            return name.as_str();
        }
        self.pool
            .file_containing_symbol(full_name)
            .and_then(|f| f.name.as_deref())
            .unwrap_or("")
    }
}

/// Deduplicates and orders `-I` roots more-specific first with `"."` last
/// (matching Bazel's `proto_common`).
#[must_use]
pub fn order_proto_roots(proto_roots: &[String]) -> Vec<String> {
    let mut non_dot = Vec::new();
    let mut seen = HashSet::new();
    for root in proto_roots {
        let key = if root.is_empty() { "." } else { root.as_str() };
        if key == "." || !seen.insert(key.to_owned()) {
            continue;
        }
        non_dot.push(key.to_owned());
    }
    non_dot.sort_by(|a, b| {
        (
            Reverse(a.matches('/').count()),
            Reverse(a.len()),
            a.as_str(),
        )
            .cmp(&(
                Reverse(b.matches('/').count()),
                Reverse(b.len()),
                b.as_str(),
            ))
    });
    non_dot.push(".".to_owned());
    non_dot
}

fn normalize_proto_input(proto_file: &Path, ordered_roots: &[String]) -> String {
    if proto_file.is_absolute()
        && let Ok(resolved_p) = proto_file.canonicalize()
    {
        for root in ordered_roots {
            if let Ok(resolved_root) = Path::new(root).canonicalize()
                && let Ok(rel) = resolved_p.strip_prefix(&resolved_root)
            {
                return rel.to_string_lossy().into_owned();
            }
        }
    }
    proto_file.to_string_lossy().into_owned()
}

fn resolve_proto_file(import_path: &str, ordered_roots: &[String]) -> Option<PathBuf> {
    let p = Path::new(import_path);
    if p.is_absolute() {
        return p.is_file().then(|| p.canonicalize().ok()).flatten();
    }
    for root in ordered_roots {
        let candidate = Path::new(root).join(import_path);
        if candidate.is_file() {
            return candidate.canonicalize().ok();
        }
    }
    None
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

fn collect_defined_symbols(
    file_proto: &FileDescriptorProto,
) -> (
    BTreeMap<String, String>,
    BTreeMap<String, String>,
    BTreeSet<String>,
) {
    let fname = file_proto.name.as_deref().unwrap_or("").to_owned();
    let pkg = file_proto.package.as_deref().unwrap_or("");
    let mut messages = BTreeMap::new();
    let mut symbols = BTreeMap::new();
    let mut packages = BTreeSet::new();

    if !pkg.is_empty() {
        let parts: Vec<&str> = pkg.split('.').collect();
        for i in 1..=parts.len() {
            packages.insert(parts[..i].join("."));
        }
    }

    fn record_enum(
        enum_proto: &EnumDescriptorProto,
        scope: &str,
        fname: &str,
        symbols: &mut BTreeMap<String, String>,
    ) {
        let enum_full = join_scope(scope, enum_proto.name.as_deref().unwrap_or(""));
        symbols.insert(enum_full, fname.to_owned());
        for val in &enum_proto.value {
            let val_full = join_scope(scope, val.name.as_deref().unwrap_or(""));
            symbols.insert(val_full, fname.to_owned());
        }
    }

    fn record_ext(
        ext_proto: &FieldDescriptorProto,
        scope: &str,
        fname: &str,
        symbols: &mut BTreeMap<String, String>,
    ) {
        let ext_full = join_scope(scope, ext_proto.name.as_deref().unwrap_or(""));
        symbols.insert(ext_full, fname.to_owned());
        let extendee = ext_proto
            .extendee
            .as_deref()
            .unwrap_or("")
            .trim_start_matches('.');
        let number = ext_proto.number.unwrap_or(0);
        symbols.insert(format!("ext:{extendee}#{number}"), fname.to_owned());
    }

    fn walk_msg(
        msg: &DescriptorProto,
        prefix: &str,
        fname: &str,
        messages: &mut BTreeMap<String, String>,
        symbols: &mut BTreeMap<String, String>,
    ) {
        let full_name = join_scope(prefix, msg.name.as_deref().unwrap_or(""));
        messages.insert(full_name.clone(), fname.to_owned());
        symbols.insert(full_name.clone(), fname.to_owned());
        for enum_proto in &msg.enum_type {
            record_enum(enum_proto, &full_name, fname, symbols);
        }
        for ext_proto in &msg.extension {
            record_ext(ext_proto, &full_name, fname, symbols);
        }
        for nested in &msg.nested_type {
            walk_msg(nested, &full_name, fname, messages, symbols);
        }
    }

    for msg in &file_proto.message_type {
        walk_msg(msg, pkg, &fname, &mut messages, &mut symbols);
    }
    for enum_proto in &file_proto.enum_type {
        record_enum(enum_proto, pkg, &fname, &mut symbols);
    }
    for ext_proto in &file_proto.extension {
        record_ext(ext_proto, pkg, &fname, &mut symbols);
    }
    for svc in &file_proto.service {
        let svc_full = join_scope(pkg, svc.name.as_deref().unwrap_or(""));
        symbols.insert(svc_full.clone(), fname.clone());
        for method in &svc.method {
            let m_name = method.name.as_deref().unwrap_or("");
            symbols.insert(format!("{svc_full}.{m_name}"), fname.clone());
        }
    }

    (messages, symbols, packages)
}

/// Parses one schema closure's descriptor sets and proto file paths.
pub fn parse_schema_spec(
    descriptor_sets: &[PathBuf],
    proto_roots: &[String],
    proto_files: &[PathBuf],
) -> Result<ParsedSchema, String> {
    let ordered_roots = order_proto_roots(proto_roots);
    let mut norm_files = Vec::new();
    let mut seen_files = HashSet::new();
    let mut resolved_files = BTreeMap::new();
    for pf in proto_files {
        let norm = normalize_proto_input(pf, &ordered_roots);
        if !seen_files.insert(norm.clone()) {
            continue;
        }
        if let Some(resolved) = resolve_proto_file(&norm, &ordered_roots) {
            resolved_files.insert(norm.clone(), resolved);
        }
        norm_files.push(norm);
    }

    let mut fingerprints = BTreeMap::new();
    let mut messages = BTreeMap::new();
    let mut symbols = BTreeMap::new();
    let mut packages = BTreeSet::new();
    let opts = decode_options();

    for ds_path in descriptor_sets {
        let bytes = std::fs::read(ds_path).map_err(|e| format!("{}: {e}", ds_path.display()))?;
        let fds = opts
            .decode_from_slice::<FileDescriptorSet>(&bytes)
            .map_err(|e| format!("decoding descriptor set {}: {e}", ds_path.display()))?;
        for file_proto in &fds.file {
            let fname = file_proto.name.as_deref().unwrap_or("").to_owned();
            if let std::collections::btree_map::Entry::Vacant(e) = fingerprints.entry(fname) {
                e.insert(file_fingerprint(file_proto));
                let (file_msgs, file_syms, file_pkgs) = collect_defined_symbols(file_proto);
                messages.extend(file_msgs);
                symbols.extend(file_syms);
                packages.extend(file_pkgs);
            }
        }
    }

    Ok(ParsedSchema {
        descriptor_sets: descriptor_sets.to_vec(),
        proto_roots: ordered_roots,
        proto_files: norm_files,
        fingerprints,
        messages,
        symbols,
        packages,
        resolved_files,
    })
}

#[derive(Default)]
struct SchemaGroup {
    fingerprints: BTreeMap<String, Vec<u8>>,
    symbols: BTreeMap<String, String>,
    packages: BTreeSet<String>,
    roots: Vec<String>,
    resolved: BTreeMap<String, PathBuf>,
}

impl SchemaGroup {
    fn from_schema(schema: &ParsedSchema) -> Self {
        Self {
            fingerprints: schema.fingerprints.clone(),
            symbols: schema.symbols.clone(),
            packages: schema.packages.clone(),
            roots: schema.proto_roots.clone(),
            resolved: schema.resolved_files.clone(),
        }
    }

    fn extend_with_roots(&mut self, schema: &ParsedSchema, roots: Vec<String>) {
        self.fingerprints.extend(
            schema
                .fingerprints
                .iter()
                .map(|(k, v)| (k.clone(), v.clone())),
        );
        self.symbols
            .extend(schema.symbols.iter().map(|(k, v)| (k.clone(), v.clone())));
        self.packages.extend(schema.packages.iter().cloned());
        self.roots = roots;
        self.resolved.extend(
            schema
                .resolved_files
                .iter()
                .map(|(k, v)| (k.clone(), v.clone())),
        );
    }

    fn extend_unchecked(&mut self, schema: &ParsedSchema) {
        let mut raw_roots = self.roots.clone();
        raw_roots.extend(schema.proto_roots.iter().cloned());
        let merged_roots = order_proto_roots(&raw_roots);
        self.extend_with_roots(schema, merged_roots);
    }

    fn try_merge(&mut self, cand: &ParsedSchema) -> bool {
        for (fname, fp) in &cand.fingerprints {
            if let Some(existing) = self.fingerprints.get(fname)
                && existing != fp
            {
                return false;
            }
        }
        for (sym, fname) in &cand.symbols {
            if let Some(existing) = self.symbols.get(sym)
                && existing != fname
            {
                return false;
            }
            if self.packages.contains(sym) {
                return false;
            }
        }
        for pkg in &cand.packages {
            if self.symbols.contains_key(pkg) {
                return false;
            }
        }
        let mut raw_roots = self.roots.clone();
        raw_roots.extend(cand.proto_roots.iter().cloned());
        let merged_roots = order_proto_roots(&raw_roots);
        for (pf, expected) in &self.resolved {
            if let Some(cand_path) = cand.resolved_files.get(pf)
                && cand_path != expected
            {
                return false;
            }
            if resolve_proto_file(pf, &merged_roots).as_ref() != Some(expected) {
                return false;
            }
        }
        for (pf, expected) in &cand.resolved_files {
            if resolve_proto_file(pf, &merged_roots).as_ref() != Some(expected) {
                return false;
            }
        }
        self.extend_with_roots(cand, merged_roots);
        true
    }
}

/// Selects the primary schema defining `target_msg` (preferring one whose
/// defining file matches `target_file`) plus every compatible peer schema.
#[must_use]
pub fn select_compatible_schemas(
    candidates: &[ParsedSchema],
    target_file: Option<&str>,
    target_msg: &str,
) -> Vec<ParsedSchema> {
    if candidates.len() <= 1 {
        return candidates.to_vec();
    }

    let exact_seeds: Vec<usize> = candidates
        .iter()
        .enumerate()
        .filter_map(|(idx, s)| {
            let tf = target_file?;
            (s.messages.get(target_msg).map(String::as_str) == Some(tf)).then_some(idx)
        })
        .collect();
    let msg_seeds: Vec<usize> = if !exact_seeds.is_empty() {
        exact_seeds
    } else {
        let matching: Vec<usize> = candidates
            .iter()
            .enumerate()
            .filter_map(|(idx, s)| s.messages.contains_key(target_msg).then_some(idx))
            .collect();
        if matching.is_empty() {
            vec![0]
        } else {
            matching
        }
    };

    let primary_idx = msg_seeds
        .into_iter()
        .max_by_key(|&idx| {
            let s = &candidates[idx];
            (
                !s.proto_files.is_empty(),
                s.fingerprints.len(),
                Reverse(idx),
            )
        })
        .unwrap_or(0);

    let primary = &candidates[primary_idx];
    let mut selected = vec![primary.clone()];
    let mut group = SchemaGroup::from_schema(primary);

    for (idx, cand) in candidates.iter().enumerate() {
        if idx != primary_idx && group.try_merge(cand) {
            selected.push(cand.clone());
        }
    }

    selected
}

/// True when `left` and `right` can share one [`SchemaIndex`] cleanly.
#[must_use]
pub fn schema_groups_compatible(left: &[ParsedSchema], right: &[ParsedSchema]) -> bool {
    if left.is_empty() || right.is_empty() {
        return true;
    }
    let mut group = SchemaGroup::from_schema(&left[0]);
    for s in &left[1..] {
        group.extend_unchecked(s);
    }
    right.iter().all(|cand| group.try_merge(cand))
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Result<Self, String> {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        for _ in 0..1000 {
            let seq = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("{prefix}_{pid}_{seq}"));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("creating temp dir {}: {e}", path.display())),
            }
        }
        Err("could not create unique temp directory for protoc".to_owned())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn compile_with_source_info(
    protoc: &Path,
    descriptor_sets: &[PathBuf],
    proto_roots: &[String],
    proto_files: &[PathBuf],
) -> Result<BTreeMap<String, FileDescriptorProto>, String> {
    let unique_roots = order_proto_roots(proto_roots);
    let mut inputs = Vec::new();
    let mut seen_inputs = HashSet::new();
    for p in proto_files {
        let s = normalize_proto_input(p, &unique_roots);
        if seen_inputs.insert(s.clone()) {
            inputs.push(s);
        }
    }
    if inputs.is_empty() {
        return Ok(BTreeMap::new());
    }

    let tmp = TempDir::new("ledare_collect_data")?;
    let out_path = tmp.path.join("source_info.binpb");

    let mut cmd = Command::new(protoc);
    cmd.arg("--include_imports")
        .arg("--include_source_info")
        .arg(format!("--descriptor_set_out={}", out_path.display()));
    if !descriptor_sets.is_empty() {
        let sep = if cfg!(windows) { ";" } else { ":" };
        let joined = descriptor_sets
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(sep);
        cmd.arg(format!("--descriptor_set_in={joined}"));
    }
    for root in &unique_roots {
        cmd.arg(format!("-I{root}"));
    }
    for input in &inputs {
        cmd.arg(input);
    }

    let output = cmd
        .output()
        .map_err(|e| format!("running {}: {e}", protoc.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "protoc --include_source_info failed ({}): {}",
            output
                .status
                .code()
                .map_or_else(|| "signal".to_owned(), |c| c.to_string()),
            stderr.trim()
        ));
    }

    let bytes =
        std::fs::read(&out_path).map_err(|e| format!("reading {}: {e}", out_path.display()))?;
    let fds = decode_options()
        .decode_from_slice::<FileDescriptorSet>(&bytes)
        .map_err(|e| format!("decoding protoc source_info output: {e}"))?;
    let mut result = BTreeMap::new();
    for f in fds.file {
        let name = f.name.clone().unwrap_or_default();
        result.insert(name, f);
    }
    Ok(result)
}

fn clean_proto_comment(raw: &str) -> String {
    let mut paragraphs: Vec<String> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in raw.lines() {
        let stripped = line.trim();
        if stripped.is_empty() {
            if !current.is_empty() {
                paragraphs.push(current.join(" "));
                current.clear();
            }
        } else {
            current.push(stripped);
        }
    }
    if !current.is_empty() {
        paragraphs.push(current.join(" "));
    }
    paragraphs.join("\n\n")
}

fn extract_source_comments(
    file_proto: &FileDescriptorProto,
) -> (HashMap<String, String>, HashMap<(String, String), String>) {
    let mut msg_docs = HashMap::new();
    let mut field_docs = HashMap::new();
    let Some(sci) = file_proto.source_code_info.as_option() else {
        return (msg_docs, field_docs);
    };

    let pkg = file_proto.package.as_deref().unwrap_or("");
    let mut msg_by_path: HashMap<Vec<i32>, String> = HashMap::new();
    let mut field_by_path: HashMap<Vec<i32>, (String, String)> = HashMap::new();

    fn walk_message(
        msg: &DescriptorProto,
        prefix: &str,
        path: &[i32],
        msg_by_path: &mut HashMap<Vec<i32>, String>,
        field_by_path: &mut HashMap<Vec<i32>, (String, String)>,
    ) {
        let full_name = join_scope(prefix, msg.name.as_deref().unwrap_or(""));
        msg_by_path.insert(path.to_vec(), full_name.clone());
        for (fi, fld) in msg.field.iter().enumerate() {
            let mut p = path.to_vec();
            p.push(2);
            p.push(fi as i32);
            field_by_path.insert(
                p,
                (
                    full_name.clone(),
                    fld.name.as_deref().unwrap_or("").to_owned(),
                ),
            );
        }
        for (ei, ext) in msg.extension.iter().enumerate() {
            let ext_full = format!("{full_name}.{}", ext.name.as_deref().unwrap_or(""));
            let extendee = ext
                .extendee
                .as_deref()
                .unwrap_or("")
                .trim_start_matches('.')
                .to_owned();
            let mut p = path.to_vec();
            p.push(6);
            p.push(ei as i32);
            field_by_path.insert(p, (extendee, format!("[{ext_full}]")));
        }
        for (ni, nested) in msg.nested_type.iter().enumerate() {
            let mut p = path.to_vec();
            p.push(3);
            p.push(ni as i32);
            walk_message(nested, &full_name, &p, msg_by_path, field_by_path);
        }
    }

    for (mi, msg) in file_proto.message_type.iter().enumerate() {
        walk_message(
            msg,
            pkg,
            &[4, mi as i32],
            &mut msg_by_path,
            &mut field_by_path,
        );
    }
    for (ei, ext) in file_proto.extension.iter().enumerate() {
        let ext_full = join_scope(pkg, ext.name.as_deref().unwrap_or(""));
        let extendee = ext
            .extendee
            .as_deref()
            .unwrap_or("")
            .trim_start_matches('.')
            .to_owned();
        field_by_path.insert(vec![7, ei as i32], (extendee, format!("[{ext_full}]")));
    }

    for loc in &sci.location {
        let raw = loc
            .leading_comments
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| loc.trailing_comments.as_deref().filter(|s| !s.is_empty()));
        let Some(raw) = raw else {
            continue;
        };
        let cleaned = clean_proto_comment(raw);
        if cleaned.is_empty() {
            continue;
        }
        if let Some(full_name) = msg_by_path.get(&loc.path) {
            msg_docs.insert(full_name.clone(), cleaned);
        } else if let Some(key) = field_by_path.get(&loc.path) {
            field_docs.insert(key.clone(), cleaned);
        }
    }

    (msg_docs, field_docs)
}

fn decode_field_options(
    field_proto: &FieldDescriptorProto,
) -> (bool, String, Option<f64>, Option<f64>) {
    let Some(opts) = field_proto.options.as_option() else {
        return (false, String::new(), None, None);
    };
    let mut variant_api = false;
    let mut dimension = String::new();
    let mut at_least = None;
    let mut at_most = None;

    for uf in opts.unknown_fields().iter() {
        match (uf.number, &uf.data) {
            (EXT_VARIANT, UnknownFieldData::Varint(v)) => variant_api = *v != 0,
            (EXT_AT_LEAST, UnknownFieldData::Fixed64(bits)) => {
                at_least = Some(f64::from_bits(*bits))
            }
            (EXT_AT_MOST, UnknownFieldData::Fixed64(bits)) => at_most = Some(f64::from_bits(*bits)),
            (EXT_DIMENSION, UnknownFieldData::LengthDelimited(bytes)) => {
                dimension = String::from_utf8_lossy(bytes).into_owned();
            }
            _ => {}
        }
    }
    (variant_api, dimension, at_least, at_most)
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

struct RawMessageSetExt {
    raw_number: i32,
    extendee: String,
    scope: String,
    full_name: String,
    message_full_name: String,
    is_message: bool,
    is_repeated: bool,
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
        out.push(RawMessageSetExt {
            raw_number: ext.number.unwrap_or(0),
            extendee,
            scope: scope.to_owned(),
            full_name,
            message_full_name,
            is_message: ext.r#type == Some(ProtoType::TYPE_MESSAGE),
            is_repeated: ext.label == Some(Label::LABEL_REPEATED),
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

fn messageset_display_keys(
    raw_exts: &[RawMessageSetExt],
) -> HashMap<(String, String), (String, Option<String>)> {
    let mut self_scoped_counts: HashMap<(&str, &str), usize> = HashMap::new();
    for ext in raw_exts {
        if ext.is_message && !ext.is_repeated && ext.scope == ext.message_full_name {
            *self_scoped_counts
                .entry((ext.extendee.as_str(), ext.message_full_name.as_str()))
                .or_insert(0) += 1;
        }
    }

    let mut keys = HashMap::with_capacity(raw_exts.len());
    for ext in raw_exts {
        let full_key = format!("[{}]", ext.full_name);
        let use_short = ext.is_message
            && !ext.is_repeated
            && ext.scope == ext.message_full_name
            && self_scoped_counts
                .get(&(ext.extendee.as_str(), ext.message_full_name.as_str()))
                .copied()
                == Some(1);
        let pair = if use_short {
            (
                format!("[{}]", ext.message_full_name),
                Some(full_key.clone()),
            )
        } else {
            (full_key.clone(), None)
        };
        keys.insert((ext.extendee.clone(), full_key), pair);
    }
    keys
}

fn index_extension(
    ext: &FieldDescriptorProto,
    scope: &str,
    f_docs: &HashMap<(String, String), String>,
    ms_keys: &HashMap<(String, String), (String, Option<String>)>,
    field_meta: &mut HashMap<(String, String), FieldMeta>,
) {
    let ext_full = join_scope(scope, ext.name.as_deref().unwrap_or(""));
    let extendee = ext
        .extendee
        .as_deref()
        .unwrap_or("")
        .trim_start_matches('.')
        .to_owned();
    let full_key = format!("[{ext_full}]");
    let display_key = ms_keys
        .get(&(extendee.clone(), full_key.clone()))
        .map_or_else(|| full_key.clone(), |(k, _)| k.clone());
    let (variant_api, dimension, at_least, at_most) = decode_field_options(ext);
    let doc = f_docs
        .get(&(extendee.clone(), full_key))
        .cloned()
        .unwrap_or_default();
    field_meta.insert(
        (extendee, display_key),
        FieldMeta {
            required: false,
            default_text: ext.default_value.clone(),
            variant_api,
            dimension,
            at_least,
            at_most,
            doc,
        },
    );
}

fn index_file(
    file_proto: &FileDescriptorProto,
    ms_keys: &HashMap<(String, String), (String, Option<String>)>,
    msg_docs: &mut HashMap<String, String>,
    field_meta: &mut HashMap<(String, String), FieldMeta>,
    msg_files: &mut HashMap<String, String>,
) {
    let (m_docs, f_docs) = extract_source_comments(file_proto);
    msg_docs.extend(m_docs);
    let pkg = file_proto.package.as_deref().unwrap_or("");
    let fname = file_proto.name.as_deref().unwrap_or("");

    fn walk(
        fname: &str,
        msg: &DescriptorProto,
        prefix: &str,
        f_docs: &HashMap<(String, String), String>,
        ms_keys: &HashMap<(String, String), (String, Option<String>)>,
        field_meta: &mut HashMap<(String, String), FieldMeta>,
        msg_files: &mut HashMap<String, String>,
    ) {
        let full_name = join_scope(prefix, msg.name.as_deref().unwrap_or(""));
        msg_files.insert(full_name.clone(), fname.to_owned());

        for fld in &msg.field {
            let fld_name = fld.name.as_deref().unwrap_or("").to_owned();
            let (variant_api, dimension, at_least, at_most) = decode_field_options(fld);
            let doc = f_docs
                .get(&(full_name.clone(), fld_name.clone()))
                .cloned()
                .unwrap_or_default();
            field_meta.insert(
                (full_name.clone(), fld_name),
                FieldMeta {
                    required: false,
                    default_text: None,
                    variant_api,
                    dimension,
                    at_least,
                    at_most,
                    doc,
                },
            );
        }

        for ext in &msg.extension {
            index_extension(ext, &full_name, f_docs, ms_keys, field_meta);
        }

        for nested in &msg.nested_type {
            walk(
                fname, nested, &full_name, f_docs, ms_keys, field_meta, msg_files,
            );
        }
    }

    for msg in &file_proto.message_type {
        walk(fname, msg, pkg, &f_docs, ms_keys, field_meta, msg_files);
    }
    for ext in &file_proto.extension {
        index_extension(ext, pkg, &f_docs, ms_keys, field_meta);
    }
}

/// Builds a [`SchemaIndex`] from compatible [`ParsedSchema`] closures.
pub fn build_schema_index(
    schemas: &[ParsedSchema],
    protoc: Option<&Path>,
) -> Result<SchemaIndex, String> {
    let mut ds_list = Vec::new();
    let mut seen_ds = HashSet::new();
    let mut roots = Vec::new();
    let mut files = Vec::new();
    let mut seen_files = HashSet::new();

    for s in schemas {
        for ds in &s.descriptor_sets {
            if seen_ds.insert(ds.clone()) {
                ds_list.push(ds.clone());
            }
        }
        roots.extend(s.proto_roots.iter().cloned());
        for pf in &s.proto_files {
            if seen_files.insert(pf.clone()) {
                files.push(PathBuf::from(pf));
            }
        }
    }

    let comment_files = if let Some(protoc_path) = protoc
        && !files.is_empty()
    {
        compile_with_source_info(protoc_path, &ds_list, &roots, &files)?
    } else {
        BTreeMap::new()
    };

    let opts = decode_options();
    let mut raw_files: BTreeMap<String, FileDescriptorProto> = BTreeMap::new();
    for ds_path in &ds_list {
        let bytes = std::fs::read(ds_path).map_err(|e| format!("{}: {e}", ds_path.display()))?;
        let fds = opts
            .decode_from_slice::<FileDescriptorSet>(&bytes)
            .map_err(|e| format!("decoding descriptor set {}: {e}", ds_path.display()))?;
        for fp in fds.file {
            let name = fp.name.clone().unwrap_or_default();
            raw_files.entry(name).or_insert(fp);
        }
    }
    for (name, fp) in comment_files {
        if fp.source_code_info.is_set() || !raw_files.contains_key(&name) {
            raw_files.insert(name, fp);
        }
    }

    let ordered = topo_sort_files(&raw_files);
    let message_sets = collect_message_sets(&ordered);
    let raw_ms_exts = collect_raw_messageset_exts(&ordered, &message_sets);
    let ms_keys = messageset_display_keys(&raw_ms_exts);

    let mut msg_docs = HashMap::new();
    let mut field_meta = HashMap::new();
    let mut msg_files = HashMap::new();
    for fp in &ordered {
        index_file(fp, &ms_keys, &mut msg_docs, &mut field_meta, &mut msg_files);
    }

    let pool_files = strip_messageset_extensions(&ordered, &message_sets);
    let fds = FileDescriptorSet {
        file: pool_files,
        ..Default::default()
    };
    let pool = DescriptorPool::new(fds).map_err(|e| format!("building descriptor pool: {e}"))?;

    let mut messageset_exts: HashMap<String, Vec<MessageSetExtInfo>> = HashMap::new();
    let mut seen_ms_ext_names: HashSet<String> = HashSet::new();
    let mut seen_ms_ext_numbers: HashSet<(String, u32)> = HashSet::new();
    for raw in raw_ms_exts {
        if !raw.is_message || raw.is_repeated {
            return Err(format!(
                "building descriptor pool: MessageSet extension {} on {} must be an optional message",
                raw.full_name, raw.extendee
            ));
        }
        let number = u32::try_from(raw.raw_number)
            .ok()
            .filter(|&n| n >= 1)
            .ok_or_else(|| {
                format!(
                    "building descriptor pool: MessageSet extension {} has invalid field number {}",
                    raw.full_name, raw.raw_number
                )
            })?;
        let extendee_idx = pool.message_index(&raw.extendee).ok_or_else(|| {
            format!(
                "building descriptor pool: unresolved MessageSet extendee {:?} on {}",
                raw.extendee, raw.full_name
            )
        })?;
        if !pool.message(extendee_idx).in_extension_range(number) {
            return Err(format!(
                "building descriptor pool: MessageSet extension {} number {number} outside {} extension ranges",
                raw.full_name, raw.extendee
            ));
        }
        let message_idx = pool.message_index(&raw.message_full_name).ok_or_else(|| {
            format!(
                "building descriptor pool: unresolved MessageSet payload type {:?} on {}",
                raw.message_full_name, raw.full_name
            )
        })?;
        if !seen_ms_ext_names.insert(raw.full_name.clone()) {
            return Err(format!(
                "building descriptor pool: duplicate MessageSet extension {:?}",
                raw.full_name
            ));
        }
        if !seen_ms_ext_numbers.insert((raw.extendee.clone(), number)) {
            return Err(format!(
                "building descriptor pool: more than one extension claims field number {number} on {}",
                raw.extendee
            ));
        }
        let full_key = format!("[{}]", raw.full_name);
        let (display_key, alt_key) = ms_keys
            .get(&(raw.extendee.clone(), full_key.clone()))
            .cloned()
            .unwrap_or((full_key, None));
        messageset_exts
            .entry(raw.extendee.clone())
            .or_default()
            .push(MessageSetExtInfo {
                number,
                extendee: raw.extendee,
                full_name: raw.full_name,
                display_key,
                alt_key,
                message_full_name: raw.message_full_name,
                message_idx,
            });
    }
    for exts in messageset_exts.values_mut() {
        exts.sort_by(|a, b| {
            (a.number, a.display_key.as_str()).cmp(&(b.number, b.display_key.as_str()))
        });
    }

    // Reuse `file_format::fields` for requiredness (`LEGACY_REQUIRED` / proto2
    // `required`) and declared `[default = ...]` values on every message field.
    for msg_name in msg_files.keys() {
        if let Some(fields) = file_format::fields(&pool, msg_name) {
            for f in fields {
                if let Some(meta) = field_meta.get_mut(&(msg_name.clone(), f.name)) {
                    meta.required = f.required;
                    meta.default_text = f.default;
                }
            }
        }
    }

    Ok(SchemaIndex {
        pool: Arc::new(pool),
        msg_docs,
        field_meta,
        msg_files,
        message_sets,
        messageset_exts,
    })
}
