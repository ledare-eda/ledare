// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a block's spec pool stored, as the look's tables read it (proposals/looks.md,
//! "The tables"): its last round's plan, with each invocation's history;
//! each stage's simulations and index, and its results' directories
//! (`spec_runner::stages`); and each call's extraction, by its id.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation};
use spec_runner::protocol::Responses;
use spec_runner::protocol::response::Outcome;
use spec_runner::stages::Stages;

/// What a spec pool stored, read.
pub struct Stored {
    /// Each invocation of its last plan, by its id.
    pub invocations: BTreeMap<String, PreparedInvocation>,
    pub stages: Stages,
    /// Each call's extraction, by its id.
    pub extracted: BTreeMap<String, Option<Outcome>>,
}

fn decoded<M: buffa::Message>(path: &Path) -> Result<M, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    build_decode::decode(&bytes).map_err(|error| format!("{}: {error}", path.display()))
}

impl Stored {
    /// The pool of the plan `manifest`, each stage's index `compiled` and
    /// simulations `simulations`, in order, its results' directories
    /// `results`, each set's in the stages' order, and its extractions
    /// `extracted`.
    ///
    /// # Safety
    ///
    /// No file under the directories of `results` may be modified or
    /// truncated while what this returns, or anything read of it, lives, as
    /// its plots are read through maps of their files (`Stages::new`).
    pub unsafe fn read(
        manifest: &Path,
        compiled: &[PathBuf],
        simulations: &[PathBuf],
        results: Vec<(String, PathBuf)>,
        extracted: &Path,
    ) -> Result<Stored, String> {
        let plan: Preparation = decoded(manifest)?;
        let mut invocations = BTreeMap::new();
        for invocation in plan.invocations {
            let id = invocation.id.clone();
            if invocations.insert(id.clone(), invocation).is_some() {
                return Err(format!("{}: {id} is planned twice", manifest.display()));
            }
        }
        // SAFETY: this function's own contract, of `results`.
        let stages = unsafe { Stages::read(compiled, simulations, results) }
            .map_err(|why| why.to_string())?;
        let responses: Responses = decoded(extracted)?;
        let mut outcomes = BTreeMap::new();
        for response in responses.responses {
            let id = response.id.clone();
            if outcomes.insert(id.clone(), response.outcome).is_some() {
                return Err(format!("{}: {id} is extracted twice", extracted.display()));
            }
        }
        Ok(Stored {
            invocations,
            stages,
            extracted: outcomes,
        })
    }
}
