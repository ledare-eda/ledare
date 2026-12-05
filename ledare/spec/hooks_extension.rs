// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.spec._hooks`: a spec of data's DC states and activities, which
//! data_spec.py makes a spec's class of, so that the checks that read a
//! spec's hooks read a spec of data's through Python as they read a Python
//! spec's (decisions/specs.md, "The checks read a spec of data's DC states
//! and activities through a spec's class that Python makes of it, ..."). It
//! links the crate `spec_fixtures` alone of the runner's, which builds each
//! hook's testbench as the runner builds a measure's. A file crosses as its
//! path, as an error names it, and its text; a message as its bytes, both
//! ways. An error is a `ValueError` with the crate's words, each diagnostic
//! of a file that doesn't check on a line of its own.

#[pyo3::pymodule]
mod _hooks {
    use buffa::{Message, MessageField};
    use circuit_rust_proto::ledare::Package;
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use spec_fixtures::hooks::Hooks as Builder;
    use spec_fixtures::load::{Block, Loaded, Text, loaded};
    use spec_fixtures::{BlockUnderTest, compile};
    use spec_format::{FileDescriptorSet, MeasurementType, read_spec};

    /// An activity's period as Python takes it: its testbench's bytes, its
    /// transient's stop and step, its most step or None, and the period
    /// that the transient ends with, in seconds.
    type Period<'py> = (Bound<'py, PyBytes>, f64, f64, Option<f64>, f64);

    fn refused(why: impl Into<String>) -> PyErr {
        PyValueError::new_err(why.into())
    }

    /// The message of `bytes`, which the build wrote or a Python object
    /// serialized in this process, to no limit of buffa's (`build_decode`).
    fn decoded<M: Message>(bytes: &[u8], what: &str) -> PyResult<M> {
        build_decode::decode(bytes).map_err(|e| refused(format!("{what} doesn't decode: {e}")))
    }

    /// A DC state's name, whether it is the typical state, and the input
    /// that it holds above its mirror image, if any.
    type State = (String, bool, Option<String>);

    /// An activity's name, and the inputs that its period holds above
    /// their mirror images.
    type Switching = (String, Vec<String>);

    /// The hooks that the spec `text`, of the file `path`, declares, in its
    /// order: its DC states, its activities, and why it declares none of
    /// either, and why its use holds no input above its mirror image,
    /// `no_dc_state`, `no_activity` and `no_steering`, each None where it
    /// gives none. Refused, each diagnostic at its place, where it doesn't
    /// read.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn declarations(
        path: &str,
        text: &str,
    ) -> PyResult<(
        Vec<State>,
        Vec<Switching>,
        Option<String>,
        Option<String>,
        Option<String>,
    )> {
        let spec = read_spec(text).map_err(|diagnostics| {
            refused(
                diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.render(path, text))
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        })?;
        let states = spec
            .dc_states
            .iter()
            .map(|state| {
                let steered = state.steered.as_option().map(|found| found.name.clone());
                (state.name.clone(), state.typical, steered)
            })
            .collect();
        let activities = spec
            .activities
            .iter()
            .map(|found| {
                let steered = found
                    .steered
                    .iter()
                    .map(|input| input.name.clone())
                    .collect();
                (found.name.clone(), steered)
            })
            .collect();
        let why = |reason: Option<&spec_format::model::Reason>| reason.map(|r| r.why.clone());
        Ok((
            states,
            activities,
            why(spec.no_dc_state.as_option()),
            why(spec.no_activity.as_option()),
            why(spec.no_steering.as_option()),
        ))
    }

    /// A spec of data's hooks, of one block under test: its bench and its
    /// spec, checked against the block's messages and the condition's, its
    /// types' descriptions and the ports of the block under test.
    #[pyclass(frozen)]
    struct Hooks {
        loaded: Loaded,
    }

    #[pymethods]
    impl Hooks {
        /// The hooks of the bench `bench_text`, of the file `bench_path`,
        /// and the spec `spec_text`, of `spec_path`, checked against
        /// `descriptors`, a `FileDescriptorSet`'s bytes, of the block's
        /// messages and the condition's, the types' descriptions, each by
        /// its name, and the block under test: `pdk`, `ledare.Pdk`'s bytes,
        /// `dut`, its circuit's, `ledare.Package`'s, its parameters and its
        /// use's requirements, messages of `parameters_type` and
        /// `requirements_type`, by their full names, and `schematic`, its
        /// source schematic's `ledare.Package`, which `schematic()` reads.
        #[new]
        #[allow(clippy::too_many_arguments)]
        fn new(
            bench_path: &str,
            bench_text: &str,
            spec_path: &str,
            spec_text: &str,
            descriptors: &[u8],
            types: Vec<(String, Vec<u8>)>,
            parameters_type: String,
            requirements_type: String,
            pdk: &[u8],
            dut: &[u8],
            parameters: Vec<u8>,
            requirements: Vec<u8>,
            schematic: &[u8],
        ) -> PyResult<Hooks> {
            let types = types
                .iter()
                .map(|(name, description)| MeasurementType::from_description(name, description))
                .collect::<Result<Vec<_>, String>>()
                .map_err(refused)?;
            let block = BlockUnderTest {
                pdk: MessageField::some(decoded::<Pdk>(pdk, "the PDK's descriptor")?),
                dut: MessageField::some(compile::Fixture {
                    testbench: MessageField::some(decoded::<Package>(dut, "the block's circuit")?),
                    ..Default::default()
                }),
                parameters,
                requirements,
                schematic: MessageField::some(decoded::<Package>(
                    schematic,
                    "the block's schematic",
                )?),
                ..Default::default()
            };
            let loaded = loaded(
                Text {
                    path: bench_path,
                    text: bench_text,
                },
                Text {
                    path: spec_path,
                    text: spec_text,
                },
                Block {
                    block,
                    descriptors: decoded::<FileDescriptorSet>(descriptors, "the descriptors")?,
                    parameters_type,
                    requirements_type,
                    types,
                },
            )
            .map_err(|errors| refused(errors.join("\n")))?;
            Ok(Hooks { loaded })
        }

        /// The testbench of the DC state `name` at `condition`,
        /// `ledare.sim.Condition`'s bytes, as protocol.py's
        /// `condition_proto` gives it: `ledare.sim.Fixture`'s
        /// bytes, of the testbench's package, without what its block
        /// carries beside its circuit, which its Python gives it.
        fn testbench<'py>(
            &self,
            py: Python<'py>,
            name: &str,
            condition: &[u8],
        ) -> PyResult<Bound<'py, PyBytes>> {
            let condition = decoded::<compile::Condition>(condition, "the condition")?;
            let built = Builder {
                loaded: &self.loaded,
            }
            .dc_state(name, &condition)
            .map_err(refused)?;
            Ok(PyBytes::new(py, &built.encode_to_vec()))
        }

        /// The period of the activity `name` at `condition`, as `testbench`
        /// gives a state's: its testbench, and its transient's stop and
        /// step, its most step or None where it states none, and the period
        /// that the transient ends with, in seconds.
        fn activity<'py>(
            &self,
            py: Python<'py>,
            name: &str,
            condition: &[u8],
        ) -> PyResult<Period<'py>> {
            let condition = decoded::<compile::Condition>(condition, "the condition")?;
            let period = Builder {
                loaded: &self.loaded,
            }
            .activity(name, &condition)
            .map_err(refused)?;
            Ok((
                PyBytes::new(py, &period.testbench.encode_to_vec()),
                period.stop_s,
                period.step_s,
                period.max_step_s,
                period.period_s,
            ))
        }
    }
}
