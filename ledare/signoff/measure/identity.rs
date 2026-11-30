// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A sign-off pool's identity, which its planner writes as its plan's
//! `Preparation.identity` (identity.proto's `PoolIdentity`): the SHA-256 of
//! what the pool is of, its immutable inputs, so that a plan prepared of
//! other inputs is another's, an empty pool's too.

use buffa::Message;
use sha2::{Digest, Sha256};

pub use identity_rust_proto::ledare::signoff::{PoolIdentity, pool_identity};

/// The identity of `found`, the SHA-256 of its encoding, in lower-case
/// hexadecimal, as `hashlib.sha256(...).hexdigest()` writes it: of its
/// declined estimates' names sorted, each once, and its overrides sorted
/// by name and figure, so that neither's order, which nothing that the
/// pool plans reads, changes it. Its estimates keep their order, by which
/// a sample deals them.
pub fn digest(found: &PoolIdentity) -> String {
    let mut found = found.clone();
    found.declined.sort();
    found.declined.dedup();
    found.overrides.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then(a.figure.to_bits().cmp(&b.figure.to_bits()))
    });
    Sha256::digest(found.encode_to_vec())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
#[path = "identity_tests.rs"]
mod tests;
