// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The entries of an interface's report, and what `emit` finds as it collects
//! them.

use buffa::EnumValue;
use physical_interface_rust_proto::ledare::{
    InterfaceCheckEntry, InterfaceCheckEntryKind, InterfaceCheckStatus, InterfaceDiagnostic,
};

pub(super) fn violated_entry(
    key: impl Into<String>,
    kind: InterfaceCheckEntryKind,
    rule: impl Into<String>,
    message: impl Into<String>,
) -> InterfaceCheckEntry {
    InterfaceCheckEntry {
        key: key.into(),
        kind: EnumValue::from(kind),
        status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
        diagnostics: vec![InterfaceDiagnostic {
            message: message.into(),
            rule: rule.into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The message of the first diagnostic in `entries`, or `otherwise` if they have
/// none.
pub(super) fn first_message(
    entries: impl IntoIterator<Item = InterfaceCheckEntry>,
    otherwise: &str,
) -> String {
    entries
        .into_iter()
        .flat_map(|e| e.diagnostics)
        .map(|d| d.message)
        .next()
        .unwrap_or_else(|| otherwise.to_string())
}

/// What `emit` has found so far: its report's entries, in order, and whether
/// every check passed.
pub(super) struct Findings {
    pub(super) entries: Vec<InterfaceCheckEntry>,
    pub(super) ok: bool,
}

impl Findings {
    pub(super) fn new() -> Self {
        Findings {
            entries: Vec::new(),
            ok: true,
        }
    }

    /// Adds an entry that fails the report.
    pub(super) fn violate(&mut self, entry: InterfaceCheckEntry) {
        self.ok = false;
        self.entries.push(entry);
    }

    /// Fails the report with a [`violated_entry`] of an occurrence, by the rule
    /// `rule`.
    pub(super) fn violate_occurrence(&mut self, key: String, rule: &str, message: String) {
        self.violate(violated_entry(
            key,
            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
            rule,
            message,
        ));
    }

    /// Fails the report with a [`violated_entry`] of a declaration, by the rule
    /// `rule`.
    pub(super) fn violate_declaration(
        &mut self,
        key: impl Into<String>,
        rule: &str,
        message: String,
    ) {
        self.violate(violated_entry(
            key,
            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
            rule,
            message,
        ));
    }

    /// Runs `check`, which adds its own entries and says whether it passed.
    pub(super) fn check(&mut self, check: impl FnOnce(&mut Vec<InterfaceCheckEntry>) -> bool) {
        let passed = check(&mut self.entries);
        self.ok &= passed;
    }
}
