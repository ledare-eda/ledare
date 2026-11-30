// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.signoff.measure._step7b_parity`: step 7b's temporary parity
//! scaffold (proposals/measurement_api.md, step 7, 7b), which 7h removes:
//! the crate `signoff_measure` called from step7b_parity_test.py and
//! framework_tests' step7b_transform_parity_test, which hold it to the
//! Python that it is to replace (step7b_compare.py). Messages cross as
//! their bytes, a raw plot as its file's bytes, and a block's values as
//! lists in their order; a refusal is a `ValueError` of "<class>: <words>",
//! or of "reported: <words>" where a check reports it.

#[pyo3::pymodule]
mod _step7b_parity {
    use buffa::Message;
    use circuit_rust_proto::ledare::{Device, Mosfet, Package};
    use data_spec_rust_proto::ledare::spec::DataSpec;
    use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use signoff_measure::extract::{self, Analysis, Terminals};
    use signoff_measure::hooks::{self, DataSpecHooks, HooksSource};
    use signoff_measure::transform;
    use signoff_readings::{Condition, Dict, Failure, Raised};

    fn decoded<M: Message + Default>(bytes: &[u8], what: &str) -> PyResult<M> {
        M::decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("{what} doesn't decode: {e}")))
    }

    fn raised(raised: Raised) -> PyErr {
        PyValueError::new_err(format!("{}: {}", raised.class.name(), raised.words))
    }

    fn failed(failure: Failure) -> PyErr {
        match failure {
            Failure::Raised(found) => raised(found),
            Failure::Reported(words) => PyValueError::new_err(format!("reported: {words}")),
        }
    }

    fn bytes<'py, M: Message>(py: Python<'py>, message: &M) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &message.encode_to_vec())
    }

    /// The analysis of `raw`'s one plot.
    fn analysis(raw: &[u8]) -> PyResult<Analysis> {
        let mut plots = extract::read_plots(raw).map_err(raised)?;
        if plots.len() != 1 {
            return Err(PyValueError::new_err("a raw plot of one plot"));
        }
        Ok(Analysis::of(plots.remove(0)))
    }

    type Listed<T> = Vec<(String, Vec<(String, T)>)>;

    fn listed<T>(found: Terminals<T>) -> Listed<T> {
        found
            .into_iter()
            .map(|(device, terminals)| (device, terminals.into_iter().collect()))
            .collect()
    }

    /// Each device of `package`: its flat name, the instances that place
    /// it, and its bytes.
    #[pyfunction]
    fn flat_devices<'py>(
        py: Python<'py>,
        package: &[u8],
    ) -> PyResult<Vec<(String, Vec<String>, Bound<'py, PyBytes>)>> {
        let package: Package = decoded(package, "a circuit")?;
        Ok(transform::flat_devices(&package)
            .map_err(raised)?
            .into_iter()
            .map(|placed| (placed.flat, placed.instances, bytes(py, &placed.device)))
            .collect())
    }

    #[pyfunction]
    fn current_probes(bench: &[u8], dut: &[u8]) -> PyResult<Vec<String>> {
        transform::current_probes(&decoded(bench, "a bench")?, &decoded(dut, "a block")?)
            .map_err(raised)
    }

    #[pyfunction]
    fn held_devices<'py>(
        py: Python<'py>,
        bench: &[u8],
        dut: &[u8],
        point: &[u8],
    ) -> PyResult<Bound<'py, PyBytes>> {
        let found = transform::held_devices(
            &decoded(bench, "a bench")?,
            &decoded(dut, "a block")?,
            &analysis(point)?,
        )
        .map_err(raised)?;
        Ok(bytes(py, &found))
    }

    #[pyfunction]
    fn metered<'py>(py: Python<'py>, bench: &[u8], dut: &[u8]) -> PyResult<Bound<'py, PyBytes>> {
        let found = transform::metered(&decoded(bench, "a bench")?, &decoded(dut, "a block")?)
            .map_err(raised)?;
        Ok(bytes(py, &found))
    }

    #[pyfunction]
    fn unit_bench<'py>(
        py: Python<'py>,
        unit: &[u8],
        amperes: f64,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let unit: Mosfet = decoded(unit, "a unit")?;
        Ok(bytes(
            py,
            &transform::unit_bench(&unit, amperes).map_err(raised)?,
        ))
    }

    #[pyfunction]
    fn passive_bench<'py>(py: Python<'py>, unit: &[u8]) -> PyResult<Bound<'py, PyBytes>> {
        let unit: Device = decoded(unit, "a unit")?;
        Ok(bytes(py, &transform::passive_bench(&unit).map_err(raised)?))
    }

    #[pyfunction]
    fn passive_analyses<'py>(py: Python<'py>, unit: &[u8]) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let unit: Device = decoded(unit, "a unit")?;
        Ok(transform::passive_analyses(&unit)
            .map_err(raised)?
            .iter()
            .map(|found| bytes(py, found))
            .collect())
    }

    #[pyfunction]
    fn read_currents(bench: &[u8], dut: &[u8], result: &[u8]) -> PyResult<Listed<f64>> {
        let found = extract::read_currents(
            &decoded(bench, "a bench")?,
            &decoded(dut, "a block")?,
            &analysis(result)?,
        );
        Ok(listed(found.map_err(raised)?))
    }

    #[pyfunction]
    fn read_voltages(bench: &[u8], dut: &[u8], result: &[u8]) -> PyResult<Listed<f64>> {
        let found = extract::read_voltages(
            &decoded(bench, "a bench")?,
            &decoded(dut, "a block")?,
            &analysis(result)?,
        );
        Ok(listed(found.map_err(raised)?))
    }

    #[pyfunction]
    fn metered_currents(bench: &[u8], dut: &[u8], result: &[u8]) -> PyResult<Listed<Vec<f64>>> {
        let found = extract::metered_currents(
            &decoded(bench, "a bench")?,
            &decoded(dut, "a block")?,
            &analysis(result)?,
        );
        Ok(listed(found.map_err(raised)?))
    }

    #[pyfunction]
    fn metered_voltages(bench: &[u8], dut: &[u8], result: &[u8]) -> PyResult<Listed<Vec<f64>>> {
        let found = extract::metered_voltages(
            &decoded(bench, "a bench")?,
            &decoded(dut, "a block")?,
            &analysis(result)?,
        );
        Ok(listed(found.map_err(raised)?))
    }

    /// The swept variable of `result`'s one plot.
    #[pyfunction]
    fn swept(result: &[u8]) -> PyResult<Vec<f64>> {
        analysis(result)?.x().map_err(raised)
    }

    #[pyfunction]
    fn passive_values(unit: &[u8], result: &[u8]) -> PyResult<(f64, f64)> {
        let unit: Device = decoded(unit, "a unit")?;
        extract::passive_values(&unit, &analysis(result)?).map_err(raised)
    }

    #[pyfunction]
    fn channel_vector(names: Vec<String>, k: usize) -> PyResult<String> {
        extract::channel_vector(&names, k)
            .map(str::to_string)
            .map_err(raised)
    }

    /// Each MOSFET's channel: its name, and its current's, drain's and
    /// source's values, with the period's times.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn channels_of(
        bench: &[u8],
        dut: &[u8],
        result: &[u8],
        start: f64,
        stop: f64,
    ) -> PyResult<(Vec<f64>, Vec<(String, Vec<f64>, Vec<f64>, Vec<f64>)>)> {
        let found = extract::channels_of(
            &decoded(bench, "a bench")?,
            &decoded(dut, "a block")?,
            &analysis(result)?,
            start,
            stop,
        )
        .map_err(failed)?;
        Ok((
            found.times,
            found
                .channels
                .into_iter()
                .map(|(flat, c)| (flat, c.amperes, c.drain_volts, c.source_volts))
                .collect(),
        ))
    }

    #[pyfunction]
    fn period(
        times: Vec<f64>,
        series: Listed<Vec<f64>>,
        start: f64,
        stop: f64,
    ) -> PyResult<(Vec<f64>, Listed<Vec<f64>>)> {
        let given: Dict<String, Dict<String, Vec<f64>>> = series
            .into_iter()
            .map(|(device, terminals)| (device, terminals.into_iter().collect()))
            .collect();
        let (times, kept) = extract::period(&times, &given, start, stop).map_err(failed)?;
        Ok((times, listed(kept)))
    }

    /// A condition of the use, its corners, its temperature and its
    /// supply's scale, and its supply and words, as a planner holds it.
    type Held = (String, String, f64, f64, f64, String);

    fn condition_of(given: Held) -> Condition {
        let (corner, passive_corner, temperature_c, supply_scale, vdd, described) = given;
        Condition {
            corner,
            passive_corner,
            temperature_c,
            supply_scale,
            vdd,
            described,
        }
    }

    /// `hooks::condition_proto` of `condition`.
    #[pyfunction]
    fn condition_proto<'py>(py: Python<'py>, condition: Held) -> Bound<'py, PyBytes> {
        bytes(py, &hooks::condition_proto(&condition_of(condition)))
    }

    /// A DC state's name, whether it is typical and its steered input; an
    /// activity's name and its steered inputs; and the spec's refusals.
    type Declared = (
        Vec<(String, bool, Option<String>)>,
        Vec<(String, Vec<String>)>,
        Option<String>,
        Option<String>,
        Option<String>,
    );

    /// `DataSpecHooks` of a spec of data, `ledare.spec.DataSpec`'s bytes, of
    /// the block under test on a PDK with its parameters and requirements.
    #[pyclass(unsendable)]
    struct Hooks {
        hooks: DataSpecHooks,
        pdk: Pdk,
    }

    #[pymethods]
    impl Hooks {
        #[new]
        fn new(
            data: &[u8],
            pdk: &[u8],
            dut: &[u8],
            parameters: Vec<u8>,
            requirements: Vec<u8>,
        ) -> PyResult<Hooks> {
            let pdk: Pdk = decoded(pdk, "a descriptor")?;
            let found: DataSpec = decoded(data, "a spec of data")?;
            let hooks = DataSpecHooks::new(
                found,
                pdk.clone(),
                decoded(dut, "a block")?,
                parameters,
                requirements,
            )
            .map_err(raised)?;
            Ok(Hooks { hooks, pdk })
        }

        fn declared(&self) -> Declared {
            let found = self.hooks.declared();
            (
                found
                    .states
                    .iter()
                    .map(|s| (s.name.clone(), s.typical, s.steered.clone()))
                    .collect(),
                found
                    .activities
                    .iter()
                    .map(|a| (a.name.clone(), a.steered.clone()))
                    .collect(),
                found.no_dc_state.clone(),
                found.no_activity.clone(),
                found.no_steering.clone(),
            )
        }

        fn dc_state<'py>(
            &self,
            py: Python<'py>,
            name: &str,
            condition: Held,
        ) -> PyResult<Bound<'py, PyBytes>> {
            let at = hooks::condition_proto(&condition_of(condition));
            Ok(bytes(py, &self.hooks.dc_state(name, &at).map_err(raised)?))
        }

        #[allow(clippy::type_complexity)]
        fn activity<'py>(
            &self,
            py: Python<'py>,
            name: &str,
            condition: Held,
        ) -> PyResult<(Bound<'py, PyBytes>, f64, f64, Option<f64>, f64)> {
            let at = hooks::condition_proto(&condition_of(condition));
            let found = self.hooks.activity(name, &at).map_err(raised)?;
            Ok((
                bytes(py, &found.testbench),
                found.stop_s,
                found.step_s,
                found.max_step_s,
                found.period_s,
            ))
        }

        /// `use_of` of `target`, its `PoolReadings.Use`'s bytes, or None.
        fn use_of<'py>(
            &self,
            py: Python<'py>,
            target: &str,
        ) -> PyResult<Option<Bound<'py, PyBytes>>> {
            let found = hooks::use_of(&self.hooks, target, &self.pdk).map_err(raised)?;
            Ok(found.map(|found| bytes(py, &found)))
        }

        /// `conditions_of` of `target`, held to the PDK's limits filled
        /// from `answers`, a `DescriptorAnswers`' bytes, where given, as the
        /// pool's planner fills them.
        fn conditions_of(&self, target: &str, answers: Option<&[u8]>) -> PyResult<Vec<Held>> {
            let pdk = match answers {
                Some(answers) => {
                    let answers: DescriptorAnswers = decoded(answers, "the answers")?;
                    signoff_pool_program::limited(self.pdk.clone(), &answers)
                        .map_err(raised)?
                        .pdk
                }
                None => self.pdk.clone(),
            };
            let tech = tech::Tech::new(pdk.clone())
                .map_err(|e| PyValueError::new_err(format!("the rules: {e}")))?;
            let found = hooks::conditions_of(&self.hooks, &tech, target, &pdk).map_err(failed)?;
            Ok(found
                .into_iter()
                .map(|c| {
                    (
                        c.corner,
                        c.passive_corner,
                        c.temperature_c,
                        c.supply_scale,
                        c.vdd,
                        c.described,
                    )
                })
                .collect())
        }
    }
}
