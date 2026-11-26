//! `ledare.signoff.resistor_currents._resistor_currents`: the resistor
//! current check's measuring and its guideline's, of the crate
//! `signoff_resistor_currents`, which resistor_currents.py gives
//! (proposals/layout_in_rust.md, step 16e): `measure`, the report of a
//! block, of its circuit, the PDK's descriptor, its answer to the hazard
//! and its readings, each as protobuf wrote it, its readings' pool's part
//! read by a callable where the check reads it. What the check refused it
//! raises as the Python raised it, of its class and words; what reading the
//! pool raised, as it raised it.

#[pyo3::pymodule]
mod _resistor_currents {
    use std::borrow::Cow;

    use buffa::{DecodeOptions, Message, MessageName};
    use circuit_rust_proto::ledare::{Package, PdkResistor};
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::{
        PyIndexError, PyKeyError, PyOverflowError, PyRecursionError, PyValueError,
        PyZeroDivisionError,
    };
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use readings_rust_proto::ledare::PoolReadings;
    use readings_rust_proto::ledare::pool_readings::{CycledDevice, Held};
    use resistor_currents_report_rust_proto::ledare::ResistorCurrentFinding;
    use signoff_devices::{Placed, Terminals};
    use signoff_readings::{Class, PartMeasured, PartReading, PoolPart, Raised, Readings};
    use signoff_resistor_currents::{Fault, Late};
    use signoff_rust_proto::ledare::{
        ResistorCurrentFigure, ResistorCurrentFigures, ResistorCurrents,
    };

    #[pymodule_init]
    fn init(module: &Bound<'_, PyModule>) -> PyResult<()> {
        module.add(
            "TRANSIENTS_UNCHECKED",
            signoff_resistor_currents::TRANSIENTS_UNCHECKED,
        )?;
        Ok(())
    }

    /// `raised` as the Python raised it, of its class.
    fn raise(py: Python<'_>, raised: Raised) -> PyErr {
        let words = raised.words;
        let of = |module: &str, name: &str| match py
            .import(module)
            .and_then(|m| m.getattr(name))
            .and_then(|class| class.call1((words.clone(),)))
        {
            Ok(error) => PyErr::from_value(error),
            Err(error) => error,
        };
        match raised.class {
            Class::ValueError => PyValueError::new_err(words),
            Class::KeyError => PyKeyError::new_err(words),
            Class::IndexError => PyIndexError::new_err(words),
            Class::TypeError => pyo3::exceptions::PyTypeError::new_err(words),
            Class::ZeroDivisionError => PyZeroDivisionError::new_err(words),
            Class::OverflowError => PyOverflowError::new_err(words),
            Class::RecursionError => PyRecursionError::new_err(words),
            // Bare, its args empty, as `next` raised it.
            Class::StopIteration => pyo3::exceptions::PyStopIteration::new_err(()),
            Class::Os(name) => of("builtins", name),
            Class::DecodeError => of("google.protobuf.message", "DecodeError"),
            Class::PdkError => of("ledare.pdk.pdk", "PdkError"),
            Class::QuantityError => of("ledare.quantity.quantity", "QuantityError"),
            Class::CellError => of("ledare.layout.cell", "CellError"),
            Class::ChannelsError => of("ledare.signoff.channel_values", "ChannelsError"),
            Class::RawFileError => of("ledare.sim.rawfile", "RawFileError"),
        }
    }

    /// `bytes` decoded as `M`: a DecodeError where they don't decode, in
    /// upb's words.
    fn decoded<M: Message + MessageName>(py: Python<'_>, bytes: &[u8]) -> PyResult<M> {
        DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|_| {
                raise(
                    py,
                    Raised::new(
                        Class::DecodeError,
                        format!("Error parsing message with type '{}'", M::FULL_NAME),
                    ),
                )
            })
    }

    /// What the check reads of `part`, the readings' pool's part as
    /// Python's message: its currents, each DC state's values and each
    /// period's times and devices' names, but no period's waveforms, which
    /// `fetched` reads of it where the check reads them.
    fn skeleton(py: Python<'_>, part: &Bound<'_, PyAny>, file: bool) -> PyResult<PoolPart> {
        let text = |name: &str| -> PyResult<String> { part.getattr(name)?.extract() };
        let mut currents = Vec::new();
        for reading in part.getattr("currents")?.try_iter()? {
            let reading = reading?;
            let which: Option<String> = reading
                .call_method1("WhichOneof", ("measured",))?
                .extract()?;
            let measured = match which.as_deref() {
                Some("held") => {
                    let bytes = reading.getattr("held")?.call_method0("SerializeToString")?;
                    let bytes = bytes.cast::<PyBytes>()?.as_bytes();
                    PartMeasured::Held(signoff_readings::Voltages::of(&decoded::<Held>(py, bytes)?))
                }
                Some("cycled") => {
                    let cycled = reading.getattr("cycled")?;
                    // Each time read in turn, of no list of them all.
                    let found = cycled.getattr("times")?;
                    let mut times = Vec::with_capacity(found.len()?);
                    for time in found.try_iter()? {
                        times.push(time?.extract::<f64>()?);
                    }
                    let mut devices = Vec::new();
                    for device in cycled.getattr("devices")?.try_iter()? {
                        devices.push(device?.getattr("name")?.extract()?);
                    }
                    PartMeasured::Cycled { times, devices }
                }
                _ => PartMeasured::Unset,
            };
            currents.push(PartReading {
                state: reading.getattr("state")?.extract()?,
                condition: reading.getattr("condition")?.extract()?,
                measured,
            });
        }
        Ok(PoolPart {
            file,
            read: part.getattr("read")?.extract()?,
            error: text("error")?,
            failure: text("failure")?,
            failure_type: text("failure_type")?,
            voltages: Vec::new(),
            currents,
        })
    }

    /// The currents of the `device`th device of `part`'s `reading`th
    /// reading of its currents, a period's, encoded and decoded alone.
    fn fetched(
        py: Python<'_>,
        part: &Bound<'_, PyAny>,
        reading: usize,
        device: usize,
    ) -> PyResult<Terminals> {
        // Borrowed of Python's bytes, not copied.
        let bytes = part
            .getattr("currents")?
            .get_item(reading)?
            .getattr("cycled")?
            .getattr("devices")?
            .get_item(device)?
            .call_method0("SerializeToString")?;
        let bytes = bytes.cast::<PyBytes>()?.as_bytes();
        Ok(signoff_readings::terminals(decoded::<CycledDevice>(
            py, bytes,
        )?))
    }

    /// `error`, which reading the pool raised in process, as the Python's
    /// `measure_target` took it: what it reports, of pool_measuring.py's
    /// `ERRORS` or a `ResistorCurrentsError`, its report's `error`;
    /// anything else raised again.
    fn sorted(py: Python<'_>, error: PyErr) -> Fault<PyErr> {
        let reported = (|| -> PyResult<bool> {
            let errors = py
                .import("ledare.signoff.pool_measuring")?
                .getattr("ERRORS")?;
            let own = py
                .import("ledare.signoff.resistor_currents.resistor_currents")?
                .getattr("ResistorCurrentsError")?;
            let value = error.value(py);
            Ok(value.is_instance(&errors)? || value.is_instance(&own)?)
        })();
        match reported {
            Ok(true) => match error.value(py).str() {
                Ok(words) => Fault::Reported(words.to_string()),
                Err(other) => Fault::Pool(other),
            },
            Ok(false) => Fault::Pool(error),
            Err(other) => Fault::Pool(other),
        }
    }

    /// What the check refused, as the Python raised it: its own refusal a
    /// `ResistorCurrentsError`, resistor_currents.py's.
    fn refused(py: Python<'_>, fault: Fault) -> PyErr {
        match fault {
            Fault::Reported(words) => match py
                .import("ledare.signoff.resistor_currents.resistor_currents")
                .and_then(|m| m.getattr("ResistorCurrentsError"))
                .and_then(|class| class.call1((words,)))
            {
                Ok(error) => PyErr::from_value(error),
                Err(error) => error,
            },
            Fault::Raised(found) => raise(py, found),
            Fault::Pool(never) => match never {},
        }
    }

    /// A device of the block's flat netlist as resistor_currents.py's
    /// functions take it, by its flat name, the instances that place it and
    /// its device's bytes (operating_point.py's `flat_devices`).
    type FlatTuple = (String, Vec<String>, Vec<u8>);

    fn placed_of(py: Python<'_>, given: Vec<FlatTuple>) -> PyResult<Vec<Placed>> {
        given
            .into_iter()
            .map(|(flat, instances, device)| {
                Ok(Placed {
                    flat,
                    instances,
                    device: decoded(py, &device)?,
                    nets: Default::default(),
                })
            })
            .collect()
    }

    fn findings<'py>(
        py: Python<'py>,
        found: &[ResistorCurrentFinding],
    ) -> Vec<Bound<'py, PyBytes>> {
        found
            .iter()
            .map(|f| PyBytes::new(py, &f.encode_to_vec()))
            .collect()
    }

    /// resistor_currents.py's `width_um` of a resistor's bytes.
    #[pyfunction]
    fn width_um(py: Python<'_>, resistor: &[u8]) -> PyResult<f64> {
        let resistor: PdkResistor = decoded(py, resistor)?;
        Ok(signoff_resistor_currents::width_um(&resistor))
    }

    /// resistor_currents.py's `current_a` of its ends' currents, `a` and
    /// `b`: the larger magnitude, the first's of two that `max` finds
    /// neither larger.
    #[pyfunction]
    fn current_a(a: f64, b: f64) -> f64 {
        let (a, b) = (a.abs(), b.abs());
        if b > a { b } else { a }
    }

    /// resistor_currents.py's `figure`: the index in `limits`' resistors of
    /// class `device_class`'s, and None, or None and the refusal's words.
    #[pyfunction]
    fn figure(
        py: Python<'_>,
        limits: &[u8],
        device_class: &str,
        hazard: &str,
    ) -> PyResult<(Option<usize>, String)> {
        let limits: ResistorCurrentFigures = decoded(py, limits)?;
        Ok(
            match signoff_resistor_currents::figure(&limits, device_class, hazard) {
                Ok(found) => (
                    limits.resistors.iter().position(|f| std::ptr::eq(f, found)),
                    String::new(),
                ),
                Err(words) => (None, words),
            },
        )
    }

    /// resistor_currents.py's `held`: the finding of `found`'s bytes held
    /// to the figure of `figure`'s.
    #[pyfunction]
    fn held<'py>(py: Python<'py>, found: &[u8], figure: &[u8]) -> PyResult<Bound<'py, PyBytes>> {
        let mut found: ResistorCurrentFinding = decoded(py, found)?;
        let figure: ResistorCurrentFigure = decoded(py, figure)?;
        signoff_resistor_currents::held(&mut found, &figure).map_err(|e| raise(py, e))?;
        Ok(PyBytes::new(py, &found.encode_to_vec()))
    }

    /// resistor_currents.py's `resistors`: of `devices`, each resistor's
    /// index and its item.
    #[pyfunction]
    fn resistors(py: Python<'_>, devices: Vec<FlatTuple>) -> PyResult<Vec<(usize, String)>> {
        let devices = placed_of(py, devices)?;
        Ok(devices
            .iter()
            .enumerate()
            .filter(|(_, placed)| {
                matches!(
                    placed.device.kind,
                    Some(circuit_rust_proto::ledare::device::Kind::PdkResistor(_))
                )
            })
            .map(|(k, placed)| {
                (
                    k,
                    signoff_items::device(&placed.instances, &placed.device.name),
                )
            })
            .collect())
    }

    /// resistor_currents.py's `state_findings`, of `states`, the readings'
    /// currents of the DC states.
    #[pyfunction]
    fn state_findings<'py>(
        py: Python<'py>,
        limits: &[u8],
        devices: Vec<FlatTuple>,
        states: &[u8],
        hazard: &str,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let limits: ResistorCurrentFigures = decoded(py, limits)?;
        let devices = placed_of(py, devices)?;
        let part: PoolReadings = decoded(py, states)?;
        let read = signoff_readings::currents(PoolPart::of(&part)).map_err(|e| raise(py, e))?;
        let held: Vec<_> = read
            .iter()
            .filter_map(|(at, found)| match found {
                signoff_readings::Currents::Held(values) => Some((at, values)),
                signoff_readings::Currents::Cycled(_) => None,
            })
            .collect();
        let found = signoff_resistor_currents::state_findings::<std::convert::Infallible>(
            &limits, &devices, &held, hazard,
        )
        .map_err(|f| refused(py, f))?;
        Ok(findings(py, &found))
    }

    /// resistor_currents.py's `transient_findings`, of `periods`, the
    /// readings' currents over the activities' periods.
    #[pyfunction]
    fn transient_findings<'py>(
        py: Python<'py>,
        devices: Vec<FlatTuple>,
        periods: &[u8],
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let devices = placed_of(py, devices)?;
        let part: PoolReadings = decoded(py, periods)?;
        let read = signoff_readings::currents(PoolPart::of(&part)).map_err(|e| raise(py, e))?;
        let cycled: Vec<_> = read
            .iter()
            .filter_map(|(at, found)| match found {
                signoff_readings::Currents::Cycled(period) => Some((at, period)),
                signoff_readings::Currents::Held(_) => None,
            })
            .collect();
        let fetch = |reading: usize, device: usize| -> Result<Terminals, Fault> {
            Ok(signoff_readings::current_device(&part, reading, device))
        };
        let found = signoff_resistor_currents::transient_findings(&devices, &cycled, &fetch)
            .map_err(|f| refused(py, f))?;
        Ok(findings(py, &found))
    }

    /// The report that `target`'s action writes of `package`, a circuit,
    /// on the PDK of `descriptor`, which answers `hazard` by `answer`, of
    /// `readings`, the readings without their pool's part, which `pool()`
    /// gives as Python's message where the check reads it, a file's
    /// (`file`) or read in process (resistor_currents.py's
    /// `measure_target`). Of readings read in process, `readings` are
    /// without their block under test too, which `dut()` gives as its
    /// bytes, or None where they have none, where the check reads it.
    #[allow(clippy::too_many_arguments)]
    #[pyfunction]
    #[pyo3(signature = (package, descriptor, hazard, answer, readings, pool, file, target, dut=None))]
    fn measure<'py>(
        py: Python<'py>,
        package: &[u8],
        descriptor: &[u8],
        hazard: &str,
        answer: &[u8],
        readings: &[u8],
        pool: Bound<'py, PyAny>,
        file: bool,
        target: &str,
        dut: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let package: Package = decoded(py, package)?;
        let pdk: Pdk = decoded(py, descriptor)?;
        let answer: ResistorCurrents = decoded(py, answer)?;
        let readings: PoolReadings = decoded(py, readings)?;
        let read = || {
            let part = pool.call0().map_err(|e| sorted(py, e))?;
            let found = skeleton(py, &part, file).map_err(Fault::Pool)?;
            let fetch = move |reading: usize, device: usize| {
                fetched(py, &part, reading, device).map_err(Fault::Pool)
            };
            Ok((found, fetch))
        };
        let head = &readings;
        let dut_of = || -> Result<Cow<'_, Package>, Fault<PyErr>> {
            let Some(dut) = &dut else {
                return Ok(Cow::Borrowed(Readings(head).dut()?));
            };
            let bytes: Option<Vec<u8>> = dut
                .call0()
                .and_then(|found| found.extract())
                .map_err(|e| sorted(py, e))?;
            match bytes {
                None => Err(Fault::Raised(Raised::new(
                    Class::ValueError,
                    "the readings have no block under test",
                ))),
                Some(bytes) => Ok(Cow::Owned(decoded(py, &bytes).map_err(Fault::Pool)?)),
            }
        };
        let late = Late {
            pool: read,
            dut: dut_of,
        };
        let report = signoff_resistor_currents::measure_target(
            &package, &pdk, hazard, &answer, &readings, late, target,
        )
        .map_err(|fault| match fault {
            Fault::Reported(words) => PyValueError::new_err(words),
            Fault::Raised(found) => raise(py, found),
            Fault::Pool(error) => error,
        })?;
        Ok(PyBytes::new(py, &report.encode_to_vec()))
    }
}
