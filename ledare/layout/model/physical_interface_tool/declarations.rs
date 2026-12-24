// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The digest of what a block declares, its [`SchematicBindings`] and its authored
//! [`PhysicalInterface`], and the versions that an authored interface may leave out.

use buffa::{Message, MessageField};
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use physical_interface::{
    FORMAT_VERSION, SEMANTICS_VERSION, clear_unknown_fields_interface, normalize,
};
use physical_interface_rust_proto::ledare::PhysicalInterface;
use sha2::{Digest, Sha256};

use crate::inputs::AuthoredInput;

/// Fills in the format and semantics versions that `authored` leaves out, and
/// says which of those that it gives aren't supported.
pub(super) fn fill_versions(authored: &mut PhysicalInterface) -> Vec<String> {
    let mut unsupported = Vec::new();
    if authored.format_version == 0 {
        authored.format_version = FORMAT_VERSION;
    } else if authored.format_version != FORMAT_VERSION {
        unsupported.push(format!(
            "unsupported authored physical interface format_version {} (expected {FORMAT_VERSION})",
            authored.format_version
        ));
    }
    if authored.semantics_version == 0 {
        authored.semantics_version = SEMANTICS_VERSION;
    } else if authored.semantics_version != SEMANTICS_VERSION {
        unsupported.push(format!(
            "unsupported authored physical interface semantics_version {} (expected \
             {SEMANTICS_VERSION})",
            authored.semantics_version
        ));
    }
    unsupported
}

fn clear_unknown_fields_bindings(bindings: &mut SchematicBindings) {
    bindings.__buffa_unknown_fields.clear();
    for port in &mut bindings.ports {
        port.__buffa_unknown_fields.clear();
    }
    for inst in &mut bindings.instances {
        inst.__buffa_unknown_fields.clear();
        for open in &mut inst.open_ports {
            open.__buffa_unknown_fields.clear();
        }
    }
}

pub(super) fn canonical_bindings_bytes(bindings: &SchematicBindings) -> Vec<u8> {
    let mut clean = bindings.clone();
    clear_unknown_fields_bindings(&mut clean);
    clean.encode_to_vec()
}

/// Computes `declarations_digest` over canonical `SchematicBindings` (unknown
/// fields stripped) and authored `PhysicalInterface` declarations.
///
/// For decoded authored declarations, strips unknown fields, clears `identity`,
/// defaults `0` versions to `FORMAT_VERSION` / `SEMANTICS_VERSION` (preserving
/// explicit non-zero versions), and normalizes regions before hashing under
/// domain tag `b"norm"` so equivalent region subdivisions keep identical
/// `declarations_digest` values. Falls back to `b"raw_invalid"` when
/// normalization fails and `b"raw_undecodable"` over raw authored bytes when
/// protobuf decoding fails, so `emit` always writes inspectable artifacts.
pub(super) fn compute_declarations_digest(
    canonical_bindings: Option<&[u8]>,
    authored: &AuthoredInput,
) -> String {
    let mut hasher = Sha256::new();
    if let Some(bytes) = canonical_bindings {
        hasher.update([1u8]);
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    } else {
        hasher.update([0u8]);
    }
    match authored {
        AuthoredInput::Absent => {
            hasher.update(0u64.to_le_bytes());
        }
        AuthoredInput::Decoded(authored_iface) => {
            let mut decl_only = (**authored_iface).clone();
            clear_unknown_fields_interface(&mut decl_only);
            decl_only.identity = MessageField::none();
            if decl_only.format_version == 0 {
                decl_only.format_version = FORMAT_VERSION;
            }
            if decl_only.semantics_version == 0 {
                decl_only.semantics_version = SEMANTICS_VERSION;
            }
            let (tag, bytes): (&[u8], Vec<u8>) = match normalize(&decl_only) {
                Ok(norm) => (b"norm", norm.encode_to_vec()),
                Err(_) => (b"raw_invalid", decl_only.encode_to_vec()),
            };
            hasher.update((tag.len() as u64).to_le_bytes());
            hasher.update(tag);
            hasher.update((bytes.len() as u64).to_le_bytes());
            hasher.update(&bytes);
        }
        AuthoredInput::Undecodable { raw_bytes, .. } => {
            let tag: &[u8] = b"raw_undecodable";
            hasher.update((tag.len() as u64).to_le_bytes());
            hasher.update(tag);
            hasher.update((raw_bytes.len() as u64).to_le_bytes());
            hasher.update(raw_bytes);
        }
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}
