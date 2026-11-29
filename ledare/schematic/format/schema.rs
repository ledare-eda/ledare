// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What types a block's `.schi` file: its parameters' descriptor, which the
//! formulas' schema reads, and the pool of descriptors that a path to a
//! message walks.

use std::sync::Arc;

use buffa_descriptor::DescriptorPool;
use formulas::Diagnostic;

/// The block's parameters message as its descriptors declare it, which types
/// a file's formulas and paths, once, before any variant: a `.schi` file
/// reads no PDK, so its formulas' schema has none
/// (`formulas::Schema::without_pdks`).
#[derive(Clone, Debug)]
pub struct Schema {
    pool: Arc<DescriptorPool>,
    formulas: formulas::Schema,
}

impl Schema {
    /// The schema of the parameters message `parameters` (its full name,
    /// `blocks.ota.OtaParameters`) of the descriptors in `pool`, or why the
    /// pool has no such message.
    pub fn new(pool: Arc<DescriptorPool>, parameters: &str) -> Result<Schema, Vec<Diagnostic>> {
        let formulas = formulas::Schema::without_pdks(&pool, parameters)?;
        Ok(Schema { pool, formulas })
    }

    /// A schema that types nothing, which the formatter reads with.
    pub(crate) fn empty() -> Schema {
        Schema {
            pool: Arc::new(DescriptorPool::default()),
            formulas: formulas::Schema::empty(),
        }
    }

    /// The full name of the parameters message.
    pub fn parameters(&self) -> &str {
        self.formulas.parameters()
    }

    /// The descriptors.
    pub fn pool(&self) -> &Arc<DescriptorPool> {
        &self.pool
    }

    /// The formulas' schema.
    pub fn formulas(&self) -> &formulas::Schema {
        &self.formulas
    }
}
