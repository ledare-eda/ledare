// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a pool stored, as the look's tables read it (proposals/done/looks.md,
//! "The tables"): its last round's plan, with each invocation's history;
//! each stage's simulations and index, and its results' directories
//! (`spec_runner::stages`); and of a spec pool or the look's own, each
//! call's extraction, by its id, where the electromigration pool, whose
//! activities no type extracts, has none (step 7).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation};
use spec_runner::protocol::Responses;
use spec_runner::protocol::response::Outcome;
use spec_runner::stages::Stages;

/// What a pool stored, read.
pub struct Stored {
    /// Each invocation of its last plan, by its id: a call's, or of a
    /// sign-off pool a stored entry's, `bench/<k>`.
    pub invocations: BTreeMap<String, PreparedInvocation>,
    pub stages: Stages,
    /// Each call's extraction, by its id; none of a sign-off pool's.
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
    /// `extracted`, none of a pool that extracts nothing.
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
        extracted: Option<&Path>,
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
        let mut outcomes = BTreeMap::new();
        if let Some(extracted) = extracted {
            let responses: Responses = decoded(extracted)?;
            for response in responses.responses {
                let id = response.id.clone();
                if outcomes.insert(id.clone(), response.outcome).is_some() {
                    return Err(format!("{}: {id} is extracted twice", extracted.display()));
                }
            }
        }
        Ok(Stored {
            invocations,
            stages,
            extracted: outcomes,
        })
    }
}
