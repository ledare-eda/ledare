// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Parsing and matching for Bazel's `--test_filter` (`TESTBRIDGE_TEST_ONLY`).
//!
//! A filter is a comma-separated list of check keys, matching the syntax of
//! `--test_tag_filters`:
//! - bare keys (or `+key`) are inclusions: only entries whose key is listed
//!   among them are judged;
//! - `-key` tokens are exclusions: entries whose key is excluded are skipped;
//! - exclusions take precedence over inclusions;
//! - a filter of `-key` exclusions alone judges every listed entry except the
//!   excluded ones;
//! - a key that the PDK does not list matches nothing on that PDK (decision 22
//!   of `docs/proposals/done/pdk_packages.md`).

use std::collections::BTreeSet;

/// A parsed `--test_filter` expression.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// Original filter expression (trimmed), empty when no filter is active.
    raw: String,
    /// Positive keys (empty means "all entries unless excluded").
    include: BTreeSet<String>,
    /// Excluded keys (`-key`).
    exclude: BTreeSet<String>,
}

impl Filter {
    /// Parses a `TESTBRIDGE_TEST_ONLY` filter string.
    ///
    /// An empty or whitespace-only string produces an inactive filter that
    /// matches every entry. Empty comma-separated segments and bare `-`/`+`
    /// tokens are ignored unless they would leave a non-empty filter with no
    /// valid tokens, in which case they are treated as an unmatched inclusion
    /// so an explicitly malformed filter selects nothing rather than judging
    /// everything unexpectedly.
    pub fn parse(raw: &str) -> Filter {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Filter::default();
        }
        let mut include = BTreeSet::new();
        let mut exclude = BTreeSet::new();
        for part in trimmed.split(',') {
            let token = part.trim();
            if token.is_empty() {
                continue;
            }
            if let Some(rest) = token.strip_prefix('-') {
                let key = rest.trim();
                if !key.is_empty() {
                    exclude.insert(key.to_owned());
                }
            } else {
                let key = token.strip_prefix('+').unwrap_or(token).trim();
                if !key.is_empty() {
                    include.insert(key.to_owned());
                }
            }
        }
        // If a non-empty filter parsed no valid tokens (e.g. `,` or `-`),
        // record the raw string as an inclusion so it matches no valid key.
        if include.is_empty() && exclude.is_empty() {
            include.insert(trimmed.to_owned());
        }
        Filter {
            raw: trimmed.to_owned(),
            include,
            exclude,
        }
    }

    /// Whether a filter was provided.
    pub fn is_active(&self) -> bool {
        !self.raw.is_empty()
    }

    /// The trimmed raw filter text.
    pub fn raw(&self) -> &str {
        &self.raw
    }

    /// Whether `key` is selected by this filter.
    pub fn matches(&self, key: &str) -> bool {
        if !self.is_active() {
            return true;
        }
        if self.exclude.contains(key) {
            return false;
        }
        self.include.is_empty() || self.include.contains(key)
    }

    /// Skip reason for an entry left out by this filter.
    pub fn skip_reason(&self) -> String {
        format!("filtered out by `{}`", self.raw)
    }

    /// The last log line when an active filter selects none of `total` listed
    /// entries on `pdk`.
    ///
    /// Distinguishes a positive filter that names no key in `listed_keys` from
    /// a filter that excludes every entry (either `-key` over all entries or
    /// `key,-key`).
    pub fn none_judged_message(&self, total: usize, pdk: &str, listed_keys: &[&str]) -> String {
        let any_positive_listed =
            !self.include.is_empty() && listed_keys.iter().any(|key| self.include.contains(*key));
        let detail = if !self.include.is_empty() && !any_positive_listed {
            format!("the filter `{}` names no entry that it lists", self.raw)
        } else {
            format!(
                "the filter `{}` excludes every entry that it lists",
                self.raw
            )
        };
        format!("judged none of the {total} entries of {pdk}: {detail}")
    }
}
