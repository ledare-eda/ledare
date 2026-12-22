// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The report's entries and diagnostics, as every part of the check makes them.

use buffa::{EnumValue, MessageField};
use physical_interface_rust_proto::ledare::{
    InterfaceCheckEntry, InterfaceCheckEntryKind, InterfaceCheckStatus, InterfaceDiagnostic,
    SourceLocation,
};

/// An entry with only its identity and its verdict.
pub(super) fn entry(
    key: String,
    kind: InterfaceCheckEntryKind,
    status: InterfaceCheckStatus,
) -> InterfaceCheckEntry {
    InterfaceCheckEntry {
        key,
        kind: EnumValue::from(kind),
        status: EnumValue::from(status),
        ..Default::default()
    }
}

/// A violation of `rule`, pointing to where what fails is declared and used.
pub(super) fn diagnostic(
    message: String,
    rule: &str,
    declaring_location: Option<SourceLocation>,
    using_location: Option<SourceLocation>,
) -> InterfaceDiagnostic {
    InterfaceDiagnostic {
        message,
        rule: rule.to_string(),
        declaring_location: opt_loc(declaring_location),
        using_location: opt_loc(using_location),
        ..Default::default()
    }
}

fn opt_loc(
    loc: Option<SourceLocation>,
) -> MessageField<SourceLocation, buffa::Inline<SourceLocation>> {
    loc.map_or_else(MessageField::none, MessageField::some)
}
