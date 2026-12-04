// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared protobuf decoding, PDK catalogue loading, and outcome types used by
//! the DRC, sign-off, and pool-check judges.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use buffa::{DecodeOptions, Message};
use buffa_descriptor::reflect::DynamicMessage;
use listing::{Dict, Taken};
use pdk_manifest::LoadedManifest;
use pdk_rust_proto::ledare::Pdk;
use signoff_rust_proto::ledare::Signoff;
use tests_program::files::{Raised, bytes_of, listing_failure, reader, runfile};

/// Compiled FileDescriptorSet for every report and PDK proto this judge reads
/// or formats as textproto.
pub(crate) static DESCRIPTORS: &[u8] = include_bytes!(env!("JUDGE_REPORT_DESCRIPTORS"));

/// Structured verdict produced by judging a single entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryVerdict {
    /// The check ran and passed.
    Passed,
    /// The check ran and failed with one or more problems.
    Failed(Vec<String>),
    /// The entry was skipped (valid opt-out, unimplemented, spec-held,
    /// layout-only in circuit-only mode, or filtered out).
    Skipped(String),
}

/// Converts a manifest load or path-resolution error into a `Raised`.
pub(crate) fn manifest_raised(error: pdk_manifest::Error) -> Raised {
    match error {
        pdk_manifest::Error::Io(path, io_err) => {
            Raised::from(report_files::os_error(&io_err, &path))
        }
        pdk_manifest::Error::NotFound(words) => Raised::new("FileNotFoundError", words),
        other => Raised::new("ValueError", other.to_string()),
    }
}

/// Converts an `answers_reading::Raised` into a `tests_program::files::Raised`.
pub(crate) fn answers_raised(raised: answers_reading::Raised) -> Raised {
    Raised::new(raised.class, raised.words)
}

/// Converts a `(class, message)` pair from a judge crate into `Raised`.
pub(crate) fn python_raised((class, said): (&'static str, impl Into<String>)) -> Raised {
    Raised::new(class, said)
}

/// DecodeError for bytes that fail to parse as `ledare.<name>`.
pub(crate) fn undecoded(name: &str) -> Raised {
    Raised::new(
        "google.protobuf.message.DecodeError",
        format!("Error parsing message with type 'ledare.{name}'"),
    )
}

/// Filters `bytes` to known fields of `ledare.<name>`.
pub(crate) fn known(bytes: &[u8], name: &str) -> Result<Vec<u8>, Raised> {
    report_files::known_fields(DESCRIPTORS, &format!("ledare.{name}"), bytes)
        .map_err(|_| undecoded(name))
}

/// Decodes `bytes` as `ledare.<name>` keeping known fields alone.
pub(crate) fn decoded<M: Message + Default>(bytes: &[u8], name: &str) -> Result<M, Raised> {
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&known(bytes, name)?)
        .map_err(|_| undecoded(name))
}

/// Cached PDK catalogues keyed by manifest rlocation, so entries sharing a
/// PDK manifest decode the descriptor and sign-off catalogue once.
#[derive(Default)]
pub(crate) struct CatalogueCache {
    loaded: HashMap<String, (DynamicMessage, Signoff)>,
}

impl CatalogueCache {
    pub(crate) fn get(
        &mut self,
        manifest_rlocation: &str,
    ) -> Result<&(DynamicMessage, Signoff), Raised> {
        if !self.loaded.contains_key(manifest_rlocation) {
            let loaded = load_catalogue(manifest_rlocation)?;
            self.loaded.insert(manifest_rlocation.to_owned(), loaded);
        }
        Ok(self
            .loaded
            .get(manifest_rlocation)
            .expect("inserted catalogue"))
    }
}

/// Loads and merges the PDK's descriptor signoff and signoff file from a
/// runfiles `PdkManifest`, matching `answers_tests::drc::catalogue_of`.
fn load_catalogue(manifest_rlocation: &str) -> Result<(DynamicMessage, Signoff), Raised> {
    let manifest_path = runfile(manifest_rlocation)?;
    let manifest = LoadedManifest::load(&manifest_path).map_err(manifest_raised)?;
    let descriptor_path = manifest.descriptor_path().map_err(manifest_raised)?;
    let descriptor: Pdk = decoded(&bytes_of(&descriptor_path)?, "Pdk")?;
    let signoff_path = manifest.signoff_path().map_err(manifest_raised)?;
    let file_bytes = known(&bytes_of(&signoff_path)?, "Signoff")?;
    let file: Signoff = decoded(&file_bytes, "Signoff")?;
    signoff_file::whole(&descriptor, &file)
        .map_err(|raised| Raised::new(&raised.class.traceback(), raised.words))?;
    let mut whole = descriptor
        .signoff
        .as_option()
        .map(Message::encode_to_vec)
        .unwrap_or_default();
    whole.extend_from_slice(&file_bytes);
    let merged: Signoff = decoded(&whole, "Signoff")?;
    let catalogue = catalogue::read(&whole).ok_or_else(|| undecoded("Signoff"))?;
    Ok((catalogue, merged))
}

/// Parses `--estimates=<pdk>|<rlocation>` arguments for `pdk`.
pub(crate) fn taken_from(arguments: &[String], pdk: &str) -> Result<Taken, Raised> {
    if arguments.is_empty() {
        return Ok(Taken::default());
    }
    let refs: Vec<&str> = arguments.iter().map(String::as_str).collect();
    listing::taken(&refs, pdk, &mut reader()).map_err(listing_failure)
}

/// Merges `extra` into `base`, preserving `base` entries if an estimate appears
/// in both.
pub(crate) fn merge_taken(base: &mut Taken, extra: &Taken) {
    for (name, why) in &extra.declined.items {
        if !base.declined.contains(name) && !base.overridden.contains(name) {
            base.declined.set(name, why.clone());
        }
    }
    for (name, why) in &extra.overridden.items {
        if !base.declined.contains(name) && !base.overridden.contains(name) {
            base.overridden.set(name, why.clone());
        }
    }
    for (name, figures) in &extra.figures.items {
        if !base.figures.contains(name) {
            base.figures.set(name, figures.clone());
        }
    }
}

/// Returns every estimate name mentioned in `taken` (declined or overridden).
pub(crate) fn taken_names(taken: &Taken) -> HashSet<String> {
    taken
        .declined
        .items
        .iter()
        .chain(taken.overridden.items.iter())
        .map(|(name, _)| name.clone())
        .collect()
}

/// Returns `true` if `path` exists, mapping I/O errors to `Raised`.
pub(crate) fn path_exists(path: &Path) -> Result<bool, Raised> {
    report_files::exists(path).map_err(Raised::from)
}

/// Builds a `Dict<T>` filtered to keys not in `excluded`.
pub(crate) fn taken_without(taken: &Taken, excluded: &HashSet<String>) -> Taken {
    let keep: HashSet<String> = taken_names(taken)
        .into_iter()
        .filter(|name| !excluded.contains(name))
        .collect();
    taken.of(&keep)
}

/// Formats an opted-out skip reason.
pub(crate) fn opt_out_skip_reason(why: &str) -> String {
    format!("opted out: {why}")
}

/// Formats a missing-report failure message for an implemented check entry.
pub(crate) fn missing_report_problem(key: &str) -> String {
    format!("{key}: no report was provided for implemented check {key}")
}

/// Formats an unanswered-report failure message for an implemented check entry.
pub(crate) fn unanswered_report_problem(key: &str, unchecked: &str) -> String {
    if unchecked.is_empty() {
        format!("{key}: the PDK lists {key} with a tool, but its report was unanswered")
    } else {
        format!(
            "{key}: the PDK lists {key} with a tool, but its report was unanswered ({unchecked})"
        )
    }
}

/// Converts `listing::Dict<listing::Entry>` to `answers_reading::Items`.
pub(crate) fn to_answers_items(entries: &Dict<listing::Entry>) -> answers_reading::Items {
    let mut kept = Dict::new();
    for (item, entry) in &entries.items {
        kept.set(item, (entry.why.clone(), entry.at_most));
    }
    kept
}
