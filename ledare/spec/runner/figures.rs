// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each call's extraction, as the pool keeps it by its id
//! (`extracted.binpb`, rounds.rs's `collected`): a message of its type's
//! result type, decoded by the types' descriptors, or why the call has none,
//! a type's error or the runner's refusal; and the figures that a spec's
//! expressions read of it, as a Python spec's test read its measurement's
//! result (`scope::read`).

use std::collections::BTreeMap;
use std::sync::Arc;

use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use quantity::evaluator::Value;

use crate::protocol;
use crate::protocol::response::Outcome;
use crate::scope::{Crossing, condition, crossing, read};

/// Every call's extraction, by its id.
pub struct Extracted {
    pool: Arc<DescriptorPool>,
    outcomes: BTreeMap<String, Result<DynamicMessage, String>>,
}

impl Extracted {
    /// `responses`' extractions, each result decoded by `pool`, which holds
    /// the types' descriptors; or why one can't be, as a result of a type
    /// that `pool` doesn't hold, or a call answered twice.
    pub fn new(
        pool: Arc<DescriptorPool>,
        responses: &protocol::Responses,
    ) -> Result<Extracted, String> {
        let mut outcomes = BTreeMap::new();
        for response in &responses.responses {
            let id = &response.id;
            let outcome = match &response.outcome {
                Some(Outcome::Result(packed)) => {
                    let mut message = DynamicMessage::new_by_name(pool.clone(), &packed.type_name)
                        .ok_or_else(|| {
                            format!(
                                "{id}: its result is a {}, which no type's descriptors hold",
                                packed.type_name
                            )
                        })?;
                    message
                        .merge_with_options(&packed.payload, &build_decode::options())
                        .map_err(|error| {
                            format!(
                                "{id}: its result doesn't decode as a {}: {error}",
                                packed.type_name
                            )
                        })?;
                    Ok(message)
                }
                Some(Outcome::Error(why)) => Err(why.clone()),
                _ => Err("its extraction gave no result".to_string()),
            };
            if outcomes.insert(id.clone(), outcome).is_some() {
                return Err(format!("{id} is extracted twice"));
            }
        }
        Ok(Extracted { pool, outcomes })
    }

    /// Why the call `id` has no result: its type's error, or the runner's
    /// refusal of its results; none where it has one.
    pub fn refusal(&self, id: &str) -> Option<String> {
        match self.outcomes.get(id) {
            Some(Ok(_)) => None,
            Some(Err(why)) => Some(why.clone()),
            None => Some("the pool extracted no result of it".to_string()),
        }
    }

    /// The figure that `path` reads of the call `id`'s result, whose
    /// measure `measure` names: a quantity in its unit, or a number; and
    /// whether it is a number (`scope::read`).
    pub fn figure(
        &self,
        id: &str,
        measure: &str,
        path: &[String],
    ) -> Result<(Value, bool), String> {
        match self.outcomes.get(id) {
            Some(Ok(message)) => read(&self.pool, message, measure, path),
            Some(Err(why)) => Err(format!("{id}: {why}")),
            None => Err(format!("{id}: the pool extracted no result of it")),
        }
    }

    /// The bool that `path` reads of the call `id`'s result, whose measure
    /// `measure` names, a condition (`scope::condition`).
    pub fn condition(&self, id: &str, measure: &str, path: &[String]) -> Result<bool, String> {
        match self.outcomes.get(id) {
            Some(Ok(message)) => condition(&self.pool, message, measure, path),
            Some(Err(why)) => Err(format!("{id}: {why}")),
            None => Err(format!("{id}: the pool extracted no result of it")),
        }
    }

    /// The collection that `path` reads across of the call `id`'s result,
    /// whose measure `measure` names, where it reads across one, each
    /// element's key and the part that reads it (`scope::crossing`).
    pub fn crossing(
        &self,
        id: &str,
        measure: &str,
        path: &[String],
    ) -> Result<Option<Crossing>, String> {
        match self.outcomes.get(id) {
            Some(Ok(message)) => crossing(&self.pool, message, measure, path),
            Some(Err(why)) => Err(format!("{id}: {why}")),
            None => Err(format!("{id}: the pool extracted no result of it")),
        }
    }
}
