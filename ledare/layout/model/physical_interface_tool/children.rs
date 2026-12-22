// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The placed direct children, each validated against its own drawn library and
//! its producer's expectation.

use std::collections::{BTreeMap, HashMap};

use physical_interface::{EmbeddedChildInstance, interface_digest, validate_child_interface};
use physical_interface_rust_proto::ledare::{
    ChildInterfaceDigest, ExpectedInterfaceIdentity, PhysicalInterface,
};

use crate::inputs::{ChildInput, decoded, read_bytes, read_tree};

/// Validated direct-child metadata retained after checking a child input
/// against its drawn library, producer expectation, and active PDK rules.
pub(super) struct ValidatedChild {
    pub(super) top_cell: String,
    pub(super) cell_fingerprint: String,
    pub(super) interface: PhysicalInterface,
}

/// The children that a block's placed instances are bound to.
pub(super) struct BoundChildren<'a> {
    /// The child field of each instance.
    pub(super) field_by_instance: BTreeMap<&'a str, &'a str>,
    /// Each consumed field's child, where it was found valid.
    pub(super) validated: HashMap<&'a str, ValidatedChild>,
}

/// How the cell `embedded` that the parent's drawn tree holds for `instance`
/// differs from the validated `child` of its field `child_field`: for each
/// difference, the kind in its entry's key and the message.
pub(super) fn embedded_mismatches(
    instance: &str,
    child_field: &str,
    embedded: &EmbeddedChildInstance,
    child: &ValidatedChild,
) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if embedded.cell_name != child.top_cell {
        out.push((
            "embedded_cell",
            format!(
                "placed instance `{instance}` embeds cell `{}` in drawn tree, but validated child \
                 field `{child_field}` expects top cell `{}`",
                embedded.cell_name, child.top_cell
            ),
        ));
    }
    if embedded.cell_fingerprint != child.cell_fingerprint {
        out.push((
            "embedded_fingerprint",
            format!(
                "placed instance `{instance}` embeds cell `{}` with fingerprint {}, but validated \
                 child field `{child_field}` expects cell_fingerprint {}",
                embedded.cell_name, embedded.cell_fingerprint, child.cell_fingerprint
            ),
        ));
    }
    out
}

/// Validates one direct child against its drawn library, producer-supplied
/// `ExpectedInterfaceIdentity` file, selected `target_label`, `pdk`, and the
/// parent's current `pdk_rules_digest`. Never self-derives expectations.
///
/// Returns the child, already verified against its drawn `Tree` and producer
/// expectation, and the digest of its interface for the parent's identity.
pub(super) fn validate_checked_child(
    child: &ChildInput,
    pdk: &str,
    pdk_rules_digest: &str,
) -> Result<(ValidatedChild, ChildInterfaceDigest), String> {
    let c_tree = read_tree(&child.cells_path)?;
    let c_iface_bytes = read_bytes(&child.interface_path)?;
    let c_iface = decoded::<PhysicalInterface>(&c_iface_bytes, &child.interface_path)?;
    let c_expected_bytes = read_bytes(&child.expected_identity_path)?;
    let expected =
        decoded::<ExpectedInterfaceIdentity>(&c_expected_bytes, &child.expected_identity_path)?;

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

    let digest = ChildInterfaceDigest {
        field: child.field.clone(),
        target_label: child.target_label.clone(),
        interface_digest: interface_digest(&c_iface),
        ..Default::default()
    };
    Ok((
        ValidatedChild {
            top_cell: expected.top_cell,
            cell_fingerprint: expected.cell_fingerprint,
            interface: c_iface,
        },
        digest,
    ))
}
