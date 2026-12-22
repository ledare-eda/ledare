// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The placed direct children, each validated against its own drawn library and
//! its producer's expectation.

use cell_tree::Tree;
use physical_interface::{interface_digest, validate_child_interface};
use physical_interface_rust_proto::ledare::{ExpectedInterfaceIdentity, PhysicalInterface};

use crate::inputs::{ChildInput, read_bytes};

/// Validated direct-child metadata retained after checking a child input
/// against its drawn library, producer expectation, and active PDK rules.
pub(super) struct ValidatedChild {
    pub(super) top_cell: String,
    pub(super) cell_fingerprint: String,
    pub(super) interface: PhysicalInterface,
}

/// Validates one direct child against its drawn library, producer-supplied
/// `ExpectedInterfaceIdentity` file, selected `target_label`, `pdk`, and the
/// parent's current `pdk_rules_digest`. Never self-derives expectations.
///
/// Returns `(top_cell, actual_interface_digest, expected_cell_fingerprint,
/// child_interface)`, all already verified against the child's drawn `Tree` and
/// producer expectation.
pub(super) fn validate_checked_child(
    child: &ChildInput,
    pdk: &str,
    pdk_rules_digest: &str,
) -> Result<(String, String, String, PhysicalInterface), String> {
    let c_cells = read_bytes(&child.cells_path)?;
    let c_tree = Tree::read(c_cells).map_err(|e| format!("{}: {e}", child.cells_path))?;
    let c_iface_bytes = read_bytes(&child.interface_path)?;
    let c_iface = build_decode::decode::<PhysicalInterface>(&c_iface_bytes)
        .map_err(|e| format!("{}: {e}", child.interface_path))?;
    let c_expected_bytes = read_bytes(&child.expected_identity_path)?;
    let expected = build_decode::decode::<ExpectedInterfaceIdentity>(&c_expected_bytes)
        .map_err(|e| format!("{}: {e}", child.expected_identity_path))?;

    if expected.target_label != child.target_label {
        return Err(format!(
            "child `{}` producer expectation target_label {:?} does not match selected target {:?}",
            child.field, expected.target_label, child.target_label
        ));
    }
    if expected.pdk != pdk {
        return Err(format!(
            "child `{}` producer expectation pdk {:?} does not match parent pdk {:?}",
            child.field, expected.pdk, pdk
        ));
    }
    validate_child_interface(&c_iface, &c_tree, &expected, Some(pdk_rules_digest))
        .map_err(|e| format!("child `{}`: {e}", child.field))?;

    let actual_digest = interface_digest(&c_iface);
    Ok((
        expected.top_cell,
        actual_digest,
        expected.cell_fingerprint,
        c_iface,
    ))
}
