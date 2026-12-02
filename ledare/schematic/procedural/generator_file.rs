// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes a block's generator file, `<name>_generator.binpb`, a binary
//! `ledare.SchematicGenerator` (ledare/block.proto), from its schematic file, a
//! script (`<name>.schi.star`) or a drawn schematic (`<name>.schi`), and
//! extracts its identity, `<name>_generator_identity.binpb`, a binary
//! `ledare.GeneratorIdentity` (docs/proposals/done/symbolic_block_macros.md, "The
//! block's description").
//!
//! Usage in generator mode (`generator_file_action` in script.bzl):
//!
//! ```text
//! generator_file --script=<cdac.schi.star> --name=<blocks/cdac/cdac.schi.star>
//!     --package=<//blocks/cdac>
//!     --descriptors=<name_parameters_descriptors.binpb>
//!     --message=<the parameters message's full name>
//!     [--child=<field>=<the child's generator file> ...]
//!     --host=<the front end's path in the runfiles>
//!     --finish=<the finish's path in the runfiles>
//!     --output=<cdac_generator.binpb>
//! ```
//!
//! Usage in identity mode (`generator_identity_action` in script.bzl):
//!
//! ```text
//! generator_file --generator=<name_generator.binpb>
//!     --output=<name_generator_identity.binpb>
//! ```

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::process::ExitCode;

use block_rust_proto::ledare::generator_identity::Generator as IdentityRecord;
use block_rust_proto::ledare::schematic_generator::{Child, Generator as GeneratorRecord};
use block_rust_proto::ledare::{GeneratorIdentity, SchematicGenerator};
use buffa::{DecodeOptions, Message as _};
use buffa_descriptor::generated::descriptor::{DescriptorProto, FileDescriptorSet};

/// The extensions of a schematic file (script.bzl, `SCHEMATIC_KINDS`).
const EXTENSIONS: &[&str] = &[".schi.star", ".schi"];

/// Flags valid only in generator mode (excluding repeatable `--child`).
const GENERATOR_FLAGS: &[&str] = &[
    "--script",
    "--name",
    "--package",
    "--descriptors",
    "--message",
    "--host",
    "--finish",
];

/// Error returned when a generator file or its identity cannot be written.
#[derive(Clone, Debug, PartialEq, Eq)]
struct GeneratorError(String);

impl fmt::Display for GeneratorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Trusted build decode options without the untrusted-input element-memory cap.
fn decode_options() -> DecodeOptions {
    DecodeOptions::new().with_element_memory_limit(usize::MAX)
}

fn join_scope(scope: &str, name: &str) -> String {
    if scope.is_empty() {
        name.to_owned()
    } else {
        format!("{scope}.{name}")
    }
}

/// The message, `outer` or one that it holds, that directly holds `message`,
/// or `None`.
fn held_by(outer: &DescriptorProto, name: &str, message: &str) -> Option<String> {
    for nested in &outer.nested_type {
        let nested_name = format!("{name}.{}", nested.name.as_deref().unwrap_or(""));
        if nested_name == message {
            return Some(name.to_owned());
        }
        if let Some(found) = held_by(nested, &nested_name, message) {
            return Some(found);
        }
    }
    None
}

/// The path of the `.proto` file in `descriptors` (a serialized
/// `FileDescriptorSet`) that defines the top-level message `message` (a full
/// proto name, e.g. `"blocks.cdac.CdacParameters"`).
fn proto_file(descriptors: &[u8], message: &str) -> Result<String, GeneratorError> {
    let files = decode_options()
        .decode_from_slice::<FileDescriptorSet>(descriptors)
        .map_err(|e| GeneratorError(format!("decoding FileDescriptorSet: {e}")))?;
    for file in &files.file {
        let package = file.package.as_deref().unwrap_or("");
        let file_name = file.name.as_deref().unwrap_or("");
        for top in &file.message_type {
            let full = join_scope(package, top.name.as_deref().unwrap_or(""));
            if full == message {
                if !file_name.ends_with(".proto") {
                    return Err(GeneratorError(format!(
                        "the descriptor set defines {message} in {file_name:?}, not a .proto file"
                    )));
                }
                return Ok(file_name.to_owned());
            }
            if let Some(held) = held_by(top, &full, message) {
                return Err(GeneratorError(format!(
                    "{message} is a message that {held} holds, and a block's \
                     parameters are a message of their file's own"
                )));
            }
        }
    }
    Err(GeneratorError(format!(
        "the descriptor set of the block's protos has no message {message}: \
         parameters_message is the full name of its parameters message, as \
         \"blocks.cdac.CdacParameters\", which the build finds among the \
         proto libraries in the block's `deps`"
    )))
}

/// Whether `script` has the extension of a schematic file (`.schi` or
/// `.schi.star`).
fn is_schematic_file(script: &str) -> bool {
    let name = script
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("");
    EXTENSIONS.iter().any(|ext| name.ends_with(ext))
}

/// A record's full content with its children by their deduplicated keys: equal
/// for two records that are one generator, which the table holds once.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct RecordKey {
    package: String,
    script: String,
    text: String,
    parameters_message: String,
    parameters_proto: String,
    host: String,
    finish: String,
    children: Vec<(String, usize)>,
}

fn record_key(record: &GeneratorRecord, children: Vec<(String, usize)>) -> RecordKey {
    RecordKey {
        package: record.package.clone(),
        script: record.script.clone(),
        text: record.text.clone(),
        parameters_message: record.parameters_message.clone(),
        parameters_proto: record.parameters_proto.clone(),
        host: record.host.clone(),
        finish: record.finish.clone(),
        children,
    }
}

/// A record's identity with its children by their deduplicated identity keys.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct IdentityKey {
    package: String,
    script: String,
    parameters_message: String,
    children: Vec<(String, usize)>,
}

/// The children of `table[index]` mapped to their deduplicated keys in `local`,
/// refusing any child whose index is not strictly after `index` in `table`.
fn mapped_children(
    table: &[GeneratorRecord],
    index: usize,
    local: &[usize],
    what: &str,
) -> Result<Vec<(String, usize)>, GeneratorError> {
    let record = &table[index];
    let mut out = Vec::with_capacity(record.children.len());
    for child in &record.children {
        let target = usize::try_from(child.generator).ok();
        let valid = target.filter(|&t| t > index && t < table.len());
        let Some(target_idx) = valid else {
            return Err(GeneratorError(format!(
                "{what} names its record {} as {}'s child {}, which isn't after it in its table",
                child.generator, record.script, child.field
            )));
        };
        out.push((child.field.clone(), local[target_idx]));
    }
    Ok(out)
}

/// The keys' reverse post-order from `root`, visiting children in `edges`
/// order, iteratively with no recursion: `root` first and every key strictly
/// before its children.
fn reverse_post_order(root: usize, edges: &[Vec<(String, usize)>]) -> Vec<usize> {
    let mut post = Vec::new();
    let mut seen = HashSet::new();
    seen.insert(root);
    let mut stack = vec![(root, 0_usize)];
    while let Some((found, next_child)) = stack.last_mut() {
        let found = *found;
        let below = &edges[found];
        if *next_child < below.len() {
            let child = below[*next_child].1;
            *next_child += 1;
            if seen.insert(child) {
                stack.push((child, 0));
            }
        } else {
            stack.pop();
            post.push(found);
        }
    }
    post.reverse();
    post
}

/// Inputs for building a block's `SchematicGenerator`.
struct GeneratorInputs<'a> {
    package: &'a str,
    script: &'a str,
    text: &'a str,
    message: &'a str,
    parameters_proto: &'a str,
    children: &'a BTreeMap<String, SchematicGenerator>,
    host: &'a str,
    finish: &'a str,
}

/// Builds the flat `SchematicGenerator` table for `inputs`: the block's record
/// first, then every distinct descendant record once, every record before its
/// children, with children sorted by field.
fn generator(inputs: &GeneratorInputs<'_>) -> Result<SchematicGenerator, GeneratorError> {
    if !is_schematic_file(inputs.script) {
        return Err(GeneratorError(format!(
            "{} is no schematic file: a drawn schematic, <name>.schi, or \
             a script, <name>.schi.star",
            inputs.script
        )));
    }

    let mut keys: HashMap<RecordKey, usize> = HashMap::new();
    let mut records: Vec<GeneratorRecord> = Vec::new();
    let mut edges: Vec<Vec<(String, usize)>> = Vec::new();

    let mut intern = |record: GeneratorRecord, children: Vec<(String, usize)>| -> usize {
        let content = record_key(&record, children.clone());
        if let Some(&found) = keys.get(&content) {
            return found;
        }
        let found = records.len();
        keys.insert(content, found);
        records.push(record);
        edges.push(children);
        found
    };

    let mut roots: Vec<(String, usize)> = Vec::with_capacity(inputs.children.len());
    for (field, file) in inputs.children {
        let table = &file.generators;
        if table.is_empty() {
            return Err(GeneratorError(format!(
                "the child {field}'s generator file has no generator"
            )));
        }
        let what = format!("the child {field}'s generator file");
        let mut local = vec![0_usize; table.len()];
        for index in (0..table.len()).rev() {
            let children = mapped_children(table, index, &local, &what)?;
            local[index] = intern(table[index].clone(), children);
        }
        roots.push((field.clone(), local[0]));
    }

    let own = GeneratorRecord {
        package: inputs.package.to_owned(),
        script: inputs.script.to_owned(),
        text: inputs.text.to_owned(),
        parameters_message: inputs.message.to_owned(),
        parameters_proto: inputs.parameters_proto.to_owned(),
        host: inputs.host.to_owned(),
        finish: inputs.finish.to_owned(),
        ..Default::default()
    };
    // `inputs.children` is a `BTreeMap`, so `roots` is already sorted by field.
    let root = intern(own, roots);

    let order = reverse_post_order(root, &edges);
    let mut index_of: HashMap<usize, u32> = HashMap::with_capacity(order.len());
    for (index, &found) in order.iter().enumerate() {
        let idx = u32::try_from(index)
            .map_err(|_| GeneratorError("generator table exceeds u32::MAX entries".to_owned()))?;
        index_of.insert(found, idx);
    }

    let mut generators = Vec::with_capacity(order.len());
    for found in order {
        let src = &records[found];
        let children = edges[found]
            .iter()
            .map(|(field, child)| Child {
                field: field.clone(),
                generator: index_of[child],
                ..Default::default()
            })
            .collect();
        generators.push(GeneratorRecord {
            package: src.package.clone(),
            script: src.script.clone(),
            text: src.text.clone(),
            parameters_message: src.parameters_message.clone(),
            parameters_proto: src.parameters_proto.clone(),
            children,
            host: src.host.clone(),
            finish: src.finish.clone(),
            ..Default::default()
        });
    }

    Ok(SchematicGenerator {
        generators,
        ..Default::default()
    })
}

/// Extracts the canonical `GeneratorIdentity` table from a `SchematicGenerator`:
/// each distinct `(package, script, parameters_message, sorted children)` once
/// in reverse post-order from the root.
fn identity(message: &SchematicGenerator) -> Result<GeneratorIdentity, GeneratorError> {
    let table = &message.generators;
    if table.is_empty() {
        return Err(GeneratorError(
            "a generator file without a generator".to_owned(),
        ));
    }

    let mut keys: HashMap<IdentityKey, usize> = HashMap::new();
    let mut records: Vec<&GeneratorRecord> = Vec::new();
    let mut edges: Vec<Vec<(String, usize)>> = Vec::new();
    let mut local = vec![0_usize; table.len()];

    for index in (0..table.len()).rev() {
        let record = &table[index];
        // Sort by field (then key), as the loader keys a generator, regardless
        // of the order in the input table.
        let mut children = mapped_children(table, index, &local, "the generator file")?;
        children.sort();
        let content = IdentityKey {
            package: record.package.clone(),
            script: record.script.clone(),
            parameters_message: record.parameters_message.clone(),
            children: children.clone(),
        };
        let found = if let Some(&existing) = keys.get(&content) {
            existing
        } else {
            let next = records.len();
            keys.insert(content, next);
            records.push(record);
            edges.push(children);
            next
        };
        local[index] = found;
    }

    let order = reverse_post_order(local[0], &edges);
    let mut index_of: HashMap<usize, u32> = HashMap::with_capacity(order.len());
    for (index, &found) in order.iter().enumerate() {
        let idx = u32::try_from(index)
            .map_err(|_| GeneratorError("identity table exceeds u32::MAX entries".to_owned()))?;
        index_of.insert(found, idx);
    }

    let mut generators = Vec::with_capacity(order.len());
    for found in order {
        let record = records[found];
        let children = edges[found]
            .iter()
            .map(|(field, child)| Child {
                field: field.clone(),
                generator: index_of[child],
                ..Default::default()
            })
            .collect();
        generators.push(IdentityRecord {
            package: record.package.clone(),
            script: record.script.clone(),
            parameters_message: record.parameters_message.clone(),
            children,
            ..Default::default()
        });
    }

    Ok(GeneratorIdentity {
        generators,
        ..Default::default()
    })
}

/// Normalizes `\r\n` and bare `\r` line endings to `\n`, matching Python's
/// `Path.read_text(encoding="utf-8")` universal-newlines behavior (while
/// preserving a leading UTF-8 BOM, which `encoding="utf-8"` keeps).
fn normalize_newlines(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    out
}

enum Command {
    Generate {
        script: String,
        name: String,
        package: String,
        descriptors: String,
        message: String,
        children: BTreeMap<String, String>,
        host: String,
        finish: String,
        output: String,
    },
    Identity {
        generator_path: String,
        output: String,
    },
}

enum RunError {
    /// CLI usage/argument error (exits with status 2, matching argparse).
    Usage(String),
    /// Runtime or validation failure (exits with status 1).
    Failure(String),
}

/// The value of `flag` given as the next argument, `--flag value`: refused
/// where there is none, or where the next is another flag, which a value
/// that begins with `--` gives as `--flag=value`.
fn separate_value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    match args.next() {
        Some(value) if !value.starts_with("--") => Ok(value),
        _ => Err(format!("{flag} requires a value")),
    }
}

fn parse_args<I>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = String>,
{
    let mut flags: BTreeMap<&'static str, String> = BTreeMap::new();
    let mut children: BTreeMap<String, String> = BTreeMap::new();
    let mut iter = args.into_iter();

    while let Some(arg) = iter.next() {
        let (flag, inline_value) = match arg.split_once('=') {
            Some((f, v)) => (f, Some(v)),
            None if arg.starts_with("--") => (arg.as_str(), None),
            None => return Err(format!("{arg}: not --flag=value or --flag value")),
        };
        if flag == "--child" {
            let value = match inline_value {
                Some(v) => v.to_owned(),
                None => separate_value(&mut iter, "--child")?,
            };
            let Some((field, path)) = value.split_once('=') else {
                return Err(format!(
                    "a child is <field>=<its generator file>, not '{value}'"
                ));
            };
            if field.is_empty() || path.is_empty() {
                return Err(format!(
                    "a child is <field>=<its generator file>, not '{value}'"
                ));
            }
            if children.insert(field.to_owned(), path.to_owned()).is_some() {
                return Err(format!("a child's field is given twice: `{field}`"));
            }
            continue;
        }
        let known = GENERATOR_FLAGS
            .iter()
            .chain(["--generator", "--output"].iter())
            .find(|known| **known == flag);
        let Some(&known) = known else {
            return Err(format!("{flag} is no flag of generator_file"));
        };
        let value = match inline_value {
            Some(v) => v.to_owned(),
            None => separate_value(&mut iter, flag)?,
        };
        if flags.insert(known, value).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }

    let output = flags
        .remove("--output")
        .ok_or_else(|| "--output is required".to_owned())?;

    if let Some(generator_path) = flags.remove("--generator") {
        if let Some((extra, _)) = flags.iter().next() {
            return Err(format!("{extra} cannot be combined with --generator"));
        }
        if !children.is_empty() {
            return Err("--child cannot be combined with --generator".to_owned());
        }
        return Ok(Command::Identity {
            generator_path,
            output,
        });
    }

    for &required in GENERATOR_FLAGS {
        if !flags.contains_key(required) {
            return Err(format!("{required} is required"));
        }
    }

    Ok(Command::Generate {
        script: flags.remove("--script").unwrap_or_default(),
        name: flags.remove("--name").unwrap_or_default(),
        package: flags.remove("--package").unwrap_or_default(),
        descriptors: flags.remove("--descriptors").unwrap_or_default(),
        message: flags.remove("--message").unwrap_or_default(),
        children,
        host: flags.remove("--host").unwrap_or_default(),
        finish: flags.remove("--finish").unwrap_or_default(),
        output,
    })
}

fn read_bytes(path: &str) -> Result<Vec<u8>, RunError> {
    std::fs::read(path).map_err(|e| RunError::Failure(format!("{path}: {e}")))
}

fn run<I>(args: I) -> Result<(), RunError>
where
    I: IntoIterator<Item = String>,
{
    match parse_args(args).map_err(RunError::Usage)? {
        Command::Generate {
            script,
            name,
            package,
            descriptors,
            message,
            children,
            host,
            finish,
            output,
        } => {
            let raw_text = String::from_utf8(read_bytes(&script)?)
                .map_err(|e| RunError::Failure(format!("{script}: {e}")))?;
            let text = normalize_newlines(&raw_text);
            let descriptors_bytes = read_bytes(&descriptors)?;
            let parameters_proto = proto_file(&descriptors_bytes, &message)
                .map_err(|e| RunError::Failure(format!("{name}: {e}")))?;

            let opts = decode_options();
            let mut decoded_children: BTreeMap<String, SchematicGenerator> = BTreeMap::new();
            for (field, path) in &children {
                let bytes = read_bytes(path)?;
                let child = opts
                    .decode_from_slice::<SchematicGenerator>(&bytes)
                    .map_err(|e| RunError::Failure(format!("{path}: {e}")))?;
                decoded_children.insert(field.clone(), child);
            }

            let written = generator(&GeneratorInputs {
                package: &package,
                script: &name,
                text: &text,
                message: &message,
                parameters_proto: &parameters_proto,
                children: &decoded_children,
                host: &host,
                finish: &finish,
            })
            .map_err(|e| RunError::Failure(format!("{name}: {e}")))?;

            std::fs::write(&output, written.encode_to_vec())
                .map_err(|e| RunError::Failure(format!("{output}: {e}")))?;
            Ok(())
        }
        Command::Identity {
            generator_path,
            output,
        } => {
            let bytes = read_bytes(&generator_path)?;
            let decoded = decode_options()
                .decode_from_slice::<SchematicGenerator>(&bytes)
                .map_err(|e| RunError::Failure(format!("{generator_path}: {e}")))?;
            let found = identity(&decoded)
                .map_err(|e| RunError::Failure(format!("{generator_path}: {e}")))?;
            std::fs::write(&output, found.encode_to_vec())
                .map_err(|e| RunError::Failure(format!("{output}: {e}")))?;
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    match run(std::env::args().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(RunError::Failure(error)) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
        Err(RunError::Usage(error)) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
#[path = "generator_file_tests.rs"]
mod tests;
