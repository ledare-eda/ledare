// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The entries of an interface's report.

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
