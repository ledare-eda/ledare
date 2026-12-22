// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the subcommands read and write: their arguments and their files.

use std::path::Path;

use physical_interface_rust_proto::ledare::PhysicalInterface;

pub(super) struct ChildInput {
    pub(super) field: String,
    pub(super) target_label: String,
    pub(super) cells_path: String,
    pub(super) interface_path: String,
    pub(super) expected_identity_path: String,
}

pub(super) fn parse_child_arg(raw: &str) -> Result<ChildInput, String> {
    // Format: <field>|<cells_path>|<interface_path>|<expected_identity_path>|<target_label>
    // Keeping `target_label` last lets diagnostic target labels contain `|` unambiguously.
    let parts: Vec<&str> = raw.splitn(5, '|').collect();
    if parts.len() != 5 {
        return Err(format!(
            "--child={raw}: expected \
             <field>|<cells>|<interface>|<expected_identity>|<target_label>"
        ));
    }
    if parts.iter().any(|p| p.is_empty()) {
        return Err(format!(
            "--child={raw}: field, cells, interface, expected_identity, and target_label must all \
             be non-empty"
        ));
    }
    Ok(ChildInput {
        field: parts[0].to_string(),
        cells_path: parts[1].to_string(),
        interface_path: parts[2].to_string(),
        expected_identity_path: parts[3].to_string(),
        target_label: parts[4].to_string(),
    })
}

pub(super) fn read_bytes(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

pub(super) fn write_bytes(path: &str, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))
}

pub(super) enum AuthoredInput {
    Absent,
    Decoded(Box<PhysicalInterface>),
    Undecodable { raw_bytes: Vec<u8>, error: String },
}
