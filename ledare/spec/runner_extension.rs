// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.spec._runner`: the runner's steps of a spec check of data, in
//! process, which a sweep runs for each variant (ledare/spec/data_run.py;
//! decisions/specs.md, "A sweep runs a spec of data's tests through the
//! runner's crate in process, ..."): each the function that a command of
//! `spec_runner` calls (ledare/spec/runner/main.rs), so that the sweep
//! builds no command line and runs what a check's actions run. A file
//! crosses as its path, as an error names it, and its text; a message as
//! its bytes, both ways; a pool's results as their directories' paths. An
//! error is a `ValueError` with the crate's words, each reason on a line of
//! its own. The crate is the sweep's alone: no check's program imports it,
//! so that an edit of it reruns no check.
//!
//! It is private to the framework. Its functions that take a pool's
//! results' directories read sessions' plots through maps of their files,
//! which is sound only while no other writer changes them, a promise that
//! Python can't make as Rust's `unsafe` does: so their callers in the
//! framework give only directories that the framework itself made and
//! keeps as they are while they run (data_run.py's `run`, of the pool that
//! ledare/spec/stages.py made), and `stage_result` maps nothing, giving the
//! plots' paths.

#[pyo3::pymodule]
mod _runner {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use buffa::Message;
    use preparation_rust_proto::ledare::spec::Preparation;
    use prost::Message as _;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use spec_format::model::{Expectation, Expression, Spec, expectation, measure};
    use spec_format::{COUPLING, FileDescriptorSet, LAYOUT, MeasurementType, read_spec, tree};
    use spec_runner::figures::Extracted;
    use spec_runner::load::{Block, Loaded, Text, loaded};
    use spec_runner::lookup::StagePlans;
    use spec_runner::plan::{Check, plan};
    use spec_runner::readback::coefficients;
    use spec_runner::report::{Check as Reported, Shard, report};
    use spec_runner::results::Results;
    use spec_runner::rounds::{First, advances, collected, extractions, gathered};
    use spec_runner::{BlockUnderTest, protocol};

    fn refused(why: impl Into<String>) -> PyErr {
        PyValueError::new_err(why.into())
    }

    fn lines(reasons: Vec<String>) -> PyErr {
        refused(reasons.join("\n"))
    }

    fn decoded<M: Message>(bytes: &[u8], what: &str) -> PyResult<M> {
        M::decode_from_slice(bytes).map_err(|e| refused(format!("{what} doesn't decode: {e}")))
    }

    /// The names that a report gives a spec's tests, `test_<name>`, in
    /// their order (decisions/specs.md, "A test is named without `test_`,
    /// ...").
    fn reported(name: &str) -> String {
        format!("test_{name}")
    }

    /// The spec `text`, of the file `path`, read; refused, each diagnostic
    /// at its place, where it doesn't read.
    fn spec_of(path: &str, text: &str) -> PyResult<Spec> {
        read_spec(text).map_err(|diagnostics| {
            lines(
                diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.render(path, text))
                    .collect(),
            )
        })
    }

    /// The tests of the spec `text`, of the file `path`, as its report names
    /// them, `test_<name>`, in their order. Refused, each diagnostic at its
    /// place, where it doesn't read.
    #[pyfunction]
    fn test_names(path: &str, text: &str) -> PyResult<Vec<String>> {
        let spec = spec_of(path, text)?;
        Ok(spec.tests.iter().map(|test| reported(&test.name)).collect())
    }

    /// Every expression of `found`: its value, or the figures of its
    /// `each({...})`, and its limit's operands.
    fn expressions(found: &Expectation) -> Vec<&Expression> {
        let mut all: Vec<&Expression> = found.value.as_option().into_iter().collect();
        all.extend(
            found
                .entries
                .iter()
                .filter_map(|entry| entry.value.as_option()),
        );
        match &found.limit {
            Some(expectation::Limit::AtLeast(bound)) | Some(expectation::Limit::AtMost(bound)) => {
                all.push(bound);
            }
            Some(expectation::Limit::Between(range)) => {
                all.extend(range.low.as_option());
                all.extend(range.high.as_option());
            }
            Some(expectation::Limit::Within(tolerance))
            | Some(expectation::Limit::WithinRelative(tolerance)) => {
                all.extend(tolerance.target.as_option());
                all.extend(tolerance.tolerance.as_option());
            }
            Some(expectation::Limit::IsTrue(_)) | None => {}
        }
        all
    }

    /// What the tests of the spec `text`, of the file `path`, that `tests`
    /// names, `test_<name>`, or all, read of the block's layout: whether an
    /// expectation reads its size, `layout().area` or `layout().width`;
    /// whether a measure is a
    /// population of the gradients' cases, which a finger's place shifts;
    /// whether one is of Monte Carlo samples, which deal an extracted
    /// block's mismatch by its units; and whether an expectation reads the
    /// wiring's coupling into a sensitive net, `layout().coupling["ibias"]`,
    /// which needs no layout drawn, of the block under test, extracted or
    /// not. Of each, the block under test carries what it reads, which a
    /// sweep draws its layout for (`dut.block_under_test`), as a Python
    /// spec's run draws it when a test first asks. Refused where the spec
    /// doesn't read.
    #[pyfunction]
    fn layout_reads(
        path: &str,
        text: &str,
        tests: Vec<String>,
    ) -> PyResult<(bool, bool, bool, bool)> {
        let spec = spec_of(path, text)?;
        let (mut area, mut gradients, mut samples, mut coupling) = (false, false, false, false);
        for test in &spec.tests {
            if !tests.is_empty() && !tests.contains(&reported(&test.name)) {
                continue;
            }
            for found in &test.measures {
                match found.population {
                    Some(measure::Population::Gradients(_)) => gradients = true,
                    Some(measure::Population::MonteCarlo(_)) => samples = true,
                    None => {}
                }
            }
            for expression in test.expectations.iter().flat_map(expressions) {
                let converted = tree(expression, true)
                    .map_err(|errors| lines(errors.into_iter().map(|(_, why)| why).collect()))?;
                for (found, _) in converted.names() {
                    match found {
                        [root, field, ..] if root == LAYOUT && field == COUPLING => coupling = true,
                        [root, ..] if root == LAYOUT => area = true,
                        _ => {}
                    }
                }
            }
        }
        Ok((area, gradients, samples, coupling))
    }

    /// Bytes, as Python gives them and takes them.
    type Bytes<'py> = Bound<'py, PyBytes>;

    /// Messages' bytes by their names: each type's calls, a round's
    /// requests by their digests.
    type Named<'py> = BTreeMap<String, Bytes<'py>>;

    /// The first round's calls and compile inputs, by each type's name, as
    /// `First` reads them.
    fn first(
        calls: &BTreeMap<String, Bytes>,
        compile_inputs: &BTreeMap<String, Bytes>,
    ) -> PyResult<First> {
        let mut found_calls = BTreeMap::new();
        for (name, bytes) in calls {
            found_calls.insert(
                name.clone(),
                decoded::<protocol::Requests>(bytes.as_bytes(), &format!("{name}'s calls"))?,
            );
        }
        let mut found_inputs = BTreeMap::new();
        for (name, bytes) in compile_inputs {
            found_inputs.insert(
                name.clone(),
                decoded::<protocol::CompileInputs>(
                    bytes.as_bytes(),
                    &format!("{name}'s compile inputs"),
                )?,
            );
        }
        First::new(found_calls, found_inputs).map_err(refused)
    }

    /// A pool's per-stage planned responses, `(stage_1based, Responses bytes)`,
    /// as `StagePlans` reads them.
    fn stage_plans(given: &[(u32, Bytes)]) -> PyResult<StagePlans> {
        let mut plans = StagePlans::new();
        for (stage, bytes) in given {
            let responses = decoded::<protocol::Responses>(
                bytes.as_bytes(),
                &format!("stage {stage}'s plans"),
            )?;
            plans.add(*stage, &responses).map_err(refused)?;
        }
        Ok(plans)
    }

    /// A pool's results, as `plan` names its sessions of several.
    ///
    /// # Safety
    ///
    /// As `Results::new`'s: no file under `found` or `mismatch` may be
    /// modified or truncated while what this returns, or anything read of
    /// it, lives.
    unsafe fn results(plan: &Preparation, found: &[String], mismatch: &[String]) -> Results {
        let paths = |given: &[String]| given.iter().map(PathBuf::from).collect();
        // SAFETY: this function's own contract.
        unsafe { Results::new(paths(found), paths(mismatch), &plan.combined) }
    }

    /// What a request's result holds.
    type StageResult<'py> = (
        String,
        BTreeMap<String, Bound<'py, PyBytes>>,
        BTreeMap<String, String>,
    );

    /// The result of the request `digest` of a pool's stage, as the runner
    /// reads it (`Results::result`): of `plan`, the stage's merged plan, a
    /// `Preparation`'s bytes, whose sessions of several it names, from the
    /// directories of the stage's results, `found` and `mismatch`, with the
    /// models that `mismatch_models` says; its own outputs and those that
    /// its session's members share, where a session of several simulated
    /// it: the request's digest, each text output's bytes and the path of
    /// each plot's Arrow file, by its own name. Refused, in `Results.read`'s
    /// words, where there is none.
    #[pyfunction]
    fn stage_result<'py>(
        py: Python<'py>,
        plan: &[u8],
        found: Vec<String>,
        mismatch: Vec<String>,
        digest: &str,
        mismatch_models: bool,
    ) -> PyResult<StageResult<'py>> {
        let plan: Preparation = decoded(plan, "the plan")?;
        let unread = |why: spec_runner::results::Unread| refused(why.to_string());
        // SAFETY: nothing of the results is mapped: this reads the session's
        // protobuf's bytes and lists its plots' paths, which it gives, and
        // the results and the session's files are gone before it returns.
        let files = unsafe { results(&plan, &found, &mismatch) }
            .result(digest, mismatch_models)
            .map_err(unread)?;
        let texts = files
            .texts()
            .into_iter()
            .map(|(name, bytes)| (name, PyBytes::new(py, &bytes)))
            .collect();
        let mut plots = BTreeMap::new();
        for name in files.names().map_err(unread)? {
            if let Some(path) = files.plot_path(&name).map_err(unread)? {
                plots.insert(name, path.to_string_lossy().into_owned());
            }
        }
        Ok((files.digest().to_string(), texts, plots))
    }

    /// Each type's calls, as bytes, by its name.
    fn encoded<'py>(py: Python<'py>, calls: BTreeMap<String, protocol::Requests>) -> Named<'py> {
        calls
            .into_iter()
            .map(|(name, found)| (name, PyBytes::new(py, &found.encode_to_vec())))
            .collect()
    }

    /// A spec check of data on one block under test: its bench and spec,
    /// checked against the block's messages and the condition's, its
    /// types' descriptions and the ports of the block under test, of which
    /// it runs the tests that it was given, or all.
    #[pyclass(frozen)]
    struct Runner {
        loaded: Loaded,
    }

    #[pymethods]
    impl Runner {
        /// The check of the bench `bench_text`, of the file `bench_path`,
        /// and the spec `spec_text`, of `spec_path`, against `descriptors`,
        /// a `FileDescriptorSet`'s bytes, of the block's messages and the
        /// condition's, the types' descriptions, each by its name, the
        /// full names of the block's parameters' and requirements'
        /// messages, and `block`, a `BlockUnderTest`'s bytes; of the spec's
        /// tests that `tests` names as a report does, `test_<name>`, or all
        /// where it names none. Refused where they don't check, each
        /// diagnostic at its place, or where `tests` names no test of the
        /// spec's.
        #[new]
        #[allow(clippy::too_many_arguments)]
        fn new(
            bench_path: &str,
            bench_text: &str,
            spec_path: &str,
            spec_text: &str,
            descriptors: &[u8],
            types: Vec<(String, Bytes)>,
            parameters_type: String,
            requirements_type: String,
            block: &[u8],
            tests: Vec<String>,
        ) -> PyResult<Runner> {
            let types = types
                .iter()
                .map(|(name, description)| {
                    MeasurementType::from_description(name, description.as_bytes())
                })
                .collect::<Result<Vec<_>, String>>()
                .map_err(refused)?;
            let mut loaded = loaded(
                Text {
                    path: bench_path,
                    text: bench_text,
                },
                Text {
                    path: spec_path,
                    text: spec_text,
                },
                Block {
                    block: decoded::<BlockUnderTest>(block, "the block under test")?,
                    descriptors: decoded::<FileDescriptorSet>(descriptors, "the descriptors")?,
                    parameters_type,
                    requirements_type,
                    types,
                },
            )
            .map_err(lines)?;
            if !tests.is_empty() {
                let known: Vec<String> = loaded
                    .spec
                    .tests
                    .iter()
                    .map(|test| reported(&test.name))
                    .collect();
                let unknown: Vec<&String> =
                    tests.iter().filter(|name| !known.contains(name)).collect();
                if !unknown.is_empty() {
                    return Err(refused(format!(
                        "{spec_path} has no test {}: its tests are {}",
                        unknown
                            .iter()
                            .map(|name| name.as_str())
                            .collect::<Vec<_>>()
                            .join(", "),
                        known.join(", ")
                    )));
                }
                loaded
                    .spec
                    .tests
                    .retain(|test| tests.contains(&reported(&test.name)));
            }
            Ok(Runner { loaded })
        }

        /// The stages that the check's pool plans, its rounds but the last:
        /// as many as its types' longest search, or 1, as a sweep's pool
        /// runs them in process (data_run.py, through stages.py).
        fn stages(&self) -> u32 {
            self.loaded
                .types
                .iter()
                .map(|found| found.max_stages)
                .max()
                .unwrap_or(1)
                .max(1)
        }

        /// The first round's calls and compile inputs, by each type's name:
        /// `(requests, compile_inputs)`, each a `Requests`' or
        /// `CompileInputs`' bytes, as `spec_runner plan` writes them; refused
        /// with every reason that a call can't be made.
        fn plan<'py>(&self, py: Python<'py>) -> PyResult<(Named<'py>, Named<'py>)> {
            let loaded = &self.loaded;
            let planned = plan(&Check {
                bench: &loaded.bench,
                spec: &loaded.spec,
                bench_file: &loaded.bench_file,
                spec_file: &loaded.spec_file,
                pool: loaded.pool.clone(),
                types: &loaded.types,
                block: &loaded.block,
                messages: &loaded.messages,
                stages: self.stages(),
                unsimulated: &[],
            })
            .map_err(lines)?;
            let mut requests = BTreeMap::new();
            let mut compile_inputs = BTreeMap::new();
            for (name, entry) in planned {
                requests.insert(
                    name.clone(),
                    PyBytes::new(py, &entry.requests.encode_to_vec()),
                );
                compile_inputs.insert(
                    name,
                    PyBytes::new(py, &entry.compile_inputs.encode_to_vec()),
                );
            }
            Ok((requests, compile_inputs))
        }

        /// The round after `previous`, the merged plan of the round before,
        /// or None for the first: where every invocation of `previous` is
        /// complete, the plan that the pool's planning tool copies without
        /// starting the runner (`preparation_merge::copy::copied`), and no
        /// requests; else, as `spec_runner gather` writes it, from
        /// `responses`, each type's program's `Responses`' bytes to the
        /// round's calls, `first`, the first round's calls by each type's
        /// name, and `first_inputs`, the first round's compile inputs. `last`
        /// is the pool's last round. The plan's bytes, and the requests' by
        /// their digests.
        #[pyo3(signature = (first, first_inputs, responses, previous, last))]
        fn gather<'py>(
            &self,
            py: Python<'py>,
            first: BTreeMap<String, Bytes>,
            first_inputs: BTreeMap<String, Bytes>,
            responses: Vec<Bytes>,
            previous: Option<Bytes>,
            last: bool,
        ) -> PyResult<(Bytes<'py>, Named<'py>)> {
            if let Some(previous) = &previous {
                let merged =
                    preparation_proto::ledare::spec::Preparation::decode(previous.as_bytes())
                        .map_err(|e| refused(format!("the previous plan doesn't decode: {e}")))?;
                if let Some(copy) = preparation_merge::copy::copied(&merged) {
                    return Ok((PyBytes::new(py, &copy.encode_to_vec()), BTreeMap::new()));
                }
            }
            let first = self::first(&first, &first_inputs)?;
            let previous = previous
                .map(|bytes| decoded::<Preparation>(bytes.as_bytes(), "the previous plan"))
                .transpose()?;
            let mut answered = BTreeMap::new();
            for bytes in &responses {
                let given = decoded::<protocol::Responses>(bytes.as_bytes(), "a type's responses")?;
                for response in given.responses {
                    let id = response.id.clone();
                    if answered.insert(id.clone(), response).is_some() {
                        return Err(refused(format!("{id} is answered twice")));
                    }
                }
            }
            let round = gathered(
                previous.as_ref(),
                &first,
                &self.loaded.types,
                &answered,
                last,
            )
            .map_err(lines)?;
            let requests = round
                .requests
                .iter()
                .map(|(digest, bytes)| (digest.clone(), PyBytes::new(py, bytes)))
                .collect();
            Ok((PyBytes::new(py, &round.plan.encode_to_vec()), requests))
        }

        /// The advances of a search's last stage after `previous`, the
        /// merged plan of the round before, from `first`, `first_inputs`,
        /// `plans` (each `(stage_1based, Responses bytes)`) and the pool's
        /// results, by each type's name, as `spec_runner advance` writes
        /// them; none of a type that has none.
        #[allow(clippy::too_many_arguments)]
        fn advance<'py>(
            &self,
            py: Python<'py>,
            previous: &[u8],
            first: BTreeMap<String, Bytes>,
            first_inputs: BTreeMap<String, Bytes>,
            found: Vec<String>,
            mismatch: Vec<String>,
            plans: Vec<(u32, Bytes)>,
        ) -> PyResult<Named<'py>> {
            let previous = decoded::<Preparation>(previous, "the previous plan")?;
            let first = self::first(&first, &first_inputs)?;
            let plans = stage_plans(&plans)?;
            // SAFETY: data_run.run, this method's only caller, gives the
            // results' directories of the pool that stages.run made in the
            // run's own directory, which only the kernel writes, and keeps
            // them as they are until the report is made; all that is read
            // of them is gone before this returns.
            let mut read = unsafe { results(&previous, &found, &mismatch) };
            let calls = advances(
                &previous,
                &first,
                &plans,
                &mut read,
                &coefficients(&self.loaded.block),
            )
            .map_err(refused)?;
            Ok(encoded(py, calls))
        }

        /// Each call's extraction from `plan`, the pool's last merged plan,
        /// `first`, `first_inputs`, `plans` (each `(stage_1based, Responses
        /// bytes)`) and its results, as `spec_runner extract` writes them:
        /// each type's calls by its name, and the calls refused, with why, a
        /// `Responses`' bytes.
        #[allow(clippy::too_many_arguments)]
        fn extract<'py>(
            &self,
            py: Python<'py>,
            plan: &[u8],
            first: BTreeMap<String, Bytes>,
            first_inputs: BTreeMap<String, Bytes>,
            found: Vec<String>,
            mismatch: Vec<String>,
            plans: Vec<(u32, Bytes)>,
        ) -> PyResult<(Named<'py>, Bytes<'py>)> {
            let plan = decoded::<Preparation>(plan, "the last plan")?;
            let first = self::first(&first, &first_inputs)?;
            let plans = stage_plans(&plans)?;
            // SAFETY: data_run.run, this method's only caller, gives the
            // results' directories of the pool that stages.run made in the
            // run's own directory, which only the kernel writes, and keeps
            // them as they are until the report is made; all that is read
            // of them is gone before this returns.
            let mut read = unsafe { results(&plan, &found, &mismatch) };
            let (calls, refused_calls) = extractions(
                &plan,
                &first,
                &plans,
                &mut read,
                &coefficients(&self.loaded.block),
            )
            .map_err(refused)?;
            Ok((
                encoded(py, calls),
                PyBytes::new(py, &refused_calls.encode_to_vec()),
            ))
        }

        /// The check's report, a `SpecReport`'s bytes, as `spec_runner
        /// report` writes it, of `plan`, the pool's last merged plan, its
        /// results, and `answered`, each type's program's `Responses`' bytes
        /// to its extractions, and the calls refused (`extract`), collected
        /// as `spec_runner collect` collects them.
        fn report<'py>(
            &self,
            py: Python<'py>,
            plan: &[u8],
            found: Vec<String>,
            mismatch: Vec<String>,
            answered: Vec<Bytes>,
        ) -> PyResult<Bytes<'py>> {
            let loaded = &self.loaded;
            let plan = decoded::<Preparation>(plan, "the last plan")?;
            let mut given = Vec::new();
            for bytes in &answered {
                given.push(decoded::<protocol::Responses>(
                    bytes.as_bytes(),
                    "a type's responses",
                )?);
            }
            let extracted =
                Extracted::new(loaded.pool.clone(), &collected(given).map_err(refused)?)
                    .map_err(refused)?;
            // SAFETY: data_run.run, this method's only caller, gives the
            // results' directories of the pool that stages.run made in the
            // run's own directory, which only the kernel writes, and keeps
            // them as they are until the report is made; all that is read
            // of them is gone before this returns.
            let mut read = unsafe { results(&plan, &found, &mismatch) };
            let made = report(
                &Reported {
                    spec: &loaded.spec,
                    spec_file: &loaded.spec_file,
                    messages: &loaded.messages,
                    block: &loaded.block,
                    plan: &plan,
                    extracted: &extracted,
                    unsimulated: &[],
                    shard: Shard::WHOLE,
                },
                &mut read,
                &coefficients(&loaded.block),
            )
            .map_err(refused)?;
            Ok(PyBytes::new(py, &made.encode_to_vec()))
        }
    }
}
