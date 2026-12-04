// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared protobuf decoding, PDK catalogue caching, PDK identity checks, and
//! outcome types used by the DRC, sign-off, and pool-check judges.

use std::collections::HashMap;

use answers_program::drc::{LoadedCatalogue, load_catalogue};
use buffa::{DecodeOptions, Message};
use listing::Taken;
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

/// Verifies that `actual_pdk` matches the list's `expected_pdk`.
pub(crate) fn check_pdk(expected_pdk: &str, actual_pdk: &str, what: &str) -> Result<(), Raised> {
    if actual_pdk != expected_pdk {
        return Err(Raised::new(
            "ValueError",
            format!("PDK mismatch: PdkList is for {expected_pdk}, but {what} is for {actual_pdk}"),
        ));
    }
    Ok(())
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
/// `answers_program::drc::load_catalogue` once per manifest and verifying that
/// both the manifest and its descriptor match `PdkList.name`.
#[derive(Default)]
pub(crate) struct CatalogueCache {
    loaded: HashMap<String, LoadedCatalogue>,
}

impl CatalogueCache {
    pub(crate) fn get_for_pdk(
        &mut self,
        manifest_rlocation: &str,
        expected_pdk: &str,
    ) -> Result<&LoadedCatalogue, Raised> {
        if !self.loaded.contains_key(manifest_rlocation) {
            let loaded = load_catalogue(manifest_rlocation)?;
            check_pdk(
                expected_pdk,
                &loaded.manifest_pdk,
                &format!("manifest {manifest_rlocation}"),
            )?;
            check_pdk(
                expected_pdk,
                &loaded.descriptor_pdk,
                &format!("descriptor of {manifest_rlocation}"),
            )?;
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

/// Formats an opted-out skip reason.
pub(crate) fn opt_out_skip_reason(why: &str) -> String {
    format!("opted out: {why}")
}

/// Formats a missing-report failure message for an implemented check entry.
pub(crate) fn missing_report_problem(key: &str) -> String {
    format!("{key}: no report was provided for implemented check {key}")
}
