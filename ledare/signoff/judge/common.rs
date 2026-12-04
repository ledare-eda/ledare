// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared protobuf decoding, PDK catalogue caching, estimate scoping, and
//! outcome types used by the DRC, sign-off, and pool-check judges.

use std::collections::{HashMap, HashSet};

use buffa::{DecodeOptions, Message};
use buffa_descriptor::reflect::DynamicMessage;
use listing::Taken;
use signoff_rust_proto::ledare::Signoff;
use tests_program::files::{Raised, listing_failure, reader};

/// Compiled FileDescriptorSet for `ledare.PdkList` and `drc.Decks`.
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

/// Decodes `bytes` as `full_name` (e.g. `"ledare.PdkList"` or `"drc.Decks"`),
/// keeping known fields alone.
pub(crate) fn decoded_full<M: Message + Default>(
    bytes: &[u8],
    full_name: &str,
) -> Result<M, Raised> {
    let err = || {
        Raised::new(
            "google.protobuf.message.DecodeError",
            format!("Error parsing message with type '{full_name}'"),
        )
    };
    let filtered = report_files::known_fields(DESCRIPTORS, full_name, bytes).map_err(|_| err())?;
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&filtered)
        .map_err(|_| err())
}

/// Cached PDK catalogues keyed by manifest rlocation, reusing
/// `answers_program::drc::catalogue_of` once per manifest.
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
            let loaded = answers_program::drc::catalogue_of(manifest_rlocation)?;
            self.loaded.insert(manifest_rlocation.to_owned(), loaded);
        }
        Ok(self
            .loaded
            .get(manifest_rlocation)
            .expect("inserted catalogue"))
    }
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

/// Builds a `Taken` filtered to estimate names not in `excluded`.
pub(crate) fn taken_without(taken: &Taken, excluded: &HashSet<String>) -> Taken {
    let keep: HashSet<String> = taken
        .declined
        .items
        .iter()
        .chain(taken.overridden.items.iter())
        .map(|(name, _)| name.clone())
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
