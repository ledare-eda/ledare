//! `ledare.signoff.voltages._voltages`: the voltage check's measuring, of
//! the crate `signoff_voltages`, which voltages.py gives
//! (proposals/layout_in_rust.md, step 16d): `measure`, the report of a
//! block, of its circuit, the PDK's descriptor, its readings and, where the
//! action has them, its answers, each as protobuf wrote it, its readings'
//! pool's part read by a callable where the check reads it, so that a
//! sweep simulates the pool only where it would have; and the check's
//! parts that voltages.py's callers and tests call, which take and give
//! their messages as bytes. What the check refused it raises as the Python
//! raised it: its own error, voltages.py's `VoltagesError`, and the
//! Python's exceptions of their classes and words; what reading the pool
//! raised, as it raised it.

#[pyo3::pymodule]
mod _voltages {
    use std::borrow::Cow;

    use buffa::{DecodeOptions, Message, MessageName};
    use circuit_rust_proto::ledare::{Device, Package};
    use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
    use estimated_figure_rust_proto::ledare::EstimatedFigure;
    use pdk_rust_proto::ledare::{Pdk, VoltageFigure, VoltageFigures};
    use pyo3::exceptions::{
        PyIndexError, PyKeyError, PyOverflowError, PyRecursionError, PyValueError,
        PyZeroDivisionError,
    };
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use readings_rust_proto::ledare::PoolReadings;
    use readings_rust_proto::ledare::pool_readings::{CycledDevice, Held};
    use signoff_readings::{
        Class, Dict, PartMeasured, PartReading, PoolPart, Raised, Readings, VoltageReadings,
    };
    use signoff_voltages::{Fault, Filled, Late, Placed, Terminals};
    use voltages_report_rust_proto::ledare::VoltageFinding;

    #[pymodule_init]
    fn init(module: &Bound<'_, PyModule>) -> PyResult<()> {
        use signoff_voltages as v;
        module.add("HAZARD", v::HAZARD)?;
        module.add("SUPPLY", v::SUPPLY)?;
        module.add("FORWARD_BIAS", v::FORWARD_BIAS)?;
        module.add("MOSFET", v::MOSFET.to_vec())?;
        module.add("PASSIVE", v::PASSIVE.to_vec())?;
        module.add("DIODE", v::DIODE.to_vec())?;
        module.add("DEVICES", v::DEVICES.map(|k| k.name()).to_vec())?;
        module.add("SUPPLY_BOUNDED", v::SUPPLY_BOUNDED.to_vec())?;
        module.add("STATIC_RELTOL", v::STATIC_RELTOL)?;
        module.add("TRANSIENT_RELTOL", v::TRANSIENT_RELTOL)?;
        module.add("VNTOL", v::VNTOL)?;
        Ok(())
    }

    /// The Python class of `module` named `name`.
    fn class<'py>(py: Python<'py>, module: &str, name: &str) -> PyResult<Bound<'py, PyAny>> {
        py.import(module)?.getattr(name)
    }

    /// `raised` as the Python raised it.
    fn raise(py: Python<'_>, raised: Raised) -> PyErr {
        let words = raised.words;
        let of = |module: &str, name: &str| match class(py, module, name) {
            Ok(class) => match class.call1((words.clone(),)) {
                Ok(error) => PyErr::from_value(error),
                Err(error) => error,
            },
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
            // The electromigration check's, which these checks never raise.
            Class::AssertionError | Class::MemoryError | Class::RuntimeError => {
                of("builtins", raised.class.name())
            }
            Class::SymmetryError => of("ledare.circuit.symmetry", "SymmetryError"),
            Class::TechError => of("ledare.layout.tech", "TechError"),
        }
    }

    /// `fault` as the Python raised it: the check's own error a
    /// `VoltagesError`; what reading the pool raised, itself.
    fn raised(py: Python<'_>, fault: Fault<PyErr>) -> PyErr {
        match fault {
            Fault::Voltages(words) => {
                match class(py, "ledare.signoff.voltages.voltages", "VoltagesError")
                    .and_then(|class| class.call1((words,)))
                {
                    Ok(error) => PyErr::from_value(error),
                    Err(error) => error,
                }
            }
            Fault::Reported(words) => PyValueError::new_err(words),
            Fault::Raised(found) => raise(py, found),
            Fault::Pool(error) => error,
        }
    }

    fn raised_of(py: Python<'_>, fault: Fault) -> PyErr {
        raised(py, fault.lift())
    }

    /// `bytes` decoded as `M`, as protobuf's Python decodes it, its
    /// repeated fields as long as a block's: a DecodeError where it
    /// doesn't.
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

    fn encoded<'py, M: Message>(py: Python<'py>, message: &M) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &message.encode_to_vec())
    }

    /// A placed device as voltages.py's `Placed` crosses: its flat name,
    /// the instances that place it, the device, and its terminals' nets.
    type PlacedTuple = (String, Vec<String>, Vec<u8>, Vec<(String, String)>);

    fn placed_of(py: Python<'_>, given: Vec<PlacedTuple>) -> PyResult<Vec<Placed>> {
        given
            .into_iter()
            .map(|(flat, instances, device, nets)| {
                Ok(Placed {
                    flat,
                    instances,
                    device: decoded(py, &device)?,
                    nets: nets.into_iter().collect(),
                })
            })
            .collect()
    }

    fn supplies_of(given: Vec<(String, f64)>) -> Dict<String, f64> {
        given.into_iter().collect()
    }

    fn findings<'py>(py: Python<'py>, found: &[VoltageFinding]) -> Vec<Bound<'py, PyBytes>> {
        found.iter().map(|f| encoded(py, f)).collect()
    }

    /// The pool's voltages that `part`, the readings' message, gives, and
    /// the message, which holds their periods' waveforms.
    fn voltages_of(py: Python<'_>, part: &[u8]) -> PyResult<(VoltageReadings, PoolReadings)> {
        let part: PoolReadings = decoded(py, part)?;
        let found = signoff_readings::voltages(PoolPart::of(&part)).map_err(|e| raise(py, e))?;
        Ok((found, part))
    }

    /// What a check reads of `part`, the readings' pool's part as Python's
    /// message, each DC state's values and each period's times and devices'
    /// names, but no period's waveforms, which `fetched` reads of it where
    /// the check reads them, so that the readings' waveforms are neither
    /// encoded nor copied whole.
    fn skeleton(py: Python<'_>, part: &Bound<'_, PyAny>, file: bool) -> PyResult<PoolPart> {
        let text = |name: &str| -> PyResult<String> { part.getattr(name)?.extract() };
        let mut voltages = Vec::new();
        for reading in part.getattr("voltages")?.try_iter()? {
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
            voltages.push(PartReading {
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
            voltages,
            currents: Vec::new(),
        })
    }

    /// The waveforms of the `device`th device of `part`'s `reading`th
    /// reading, a period's, encoded and decoded alone.
    fn fetched(
        py: Python<'_>,
        part: &Bound<'_, PyAny>,
        reading: usize,
        device: usize,
    ) -> PyResult<Terminals> {
        // Borrowed of Python's bytes, not copied.
        let bytes = part
            .getattr("voltages")?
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
    /// `ERRORS` or a `VoltagesError`, its report's `error`, in its words;
    /// anything else raised again.
    fn sorted(py: Python<'_>, error: PyErr) -> Fault<PyErr> {
        let reported = (|| -> PyResult<bool> {
            let errors = class(py, "ledare.signoff.pool_measuring", "ERRORS")?;
            let own = class(py, "ledare.signoff.voltages.voltages", "VoltagesError")?;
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

    /// The report that `target`'s action writes of `package`, a circuit,
    /// on the PDK of `descriptor`, of `readings`, the readings without
    /// their pool's part, which `pool()` gives as Python's message where
    /// the check reads it, a file's (`file`) or read in process, with
    /// `answers`, the descriptor's answers filled from Ledare's estimates,
    /// where given (voltages.py's `measure_target`). Of readings read in
    /// process, `readings` are without their block under test too, which
    /// `dut()` gives as its bytes, or None where they have none, where the
    /// check reads it; and of answers filled in process, each fill holds
    /// its hazard, figure and field, and `record(k)` gives the `k`th
    /// fill's whole record as its bytes, where the check puts it in words.
    #[allow(clippy::too_many_arguments)]
    #[pyfunction]
    #[pyo3(signature = (package, descriptor, readings, pool, file, target, answers, dut=None, record=None))]
    fn measure<'py>(
        py: Python<'py>,
        package: &[u8],
        descriptor: &[u8],
        readings: &[u8],
        pool: Bound<'py, PyAny>,
        file: bool,
        target: &str,
        answers: Option<&[u8]>,
        dut: Option<Bound<'py, PyAny>>,
        record: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let package: Package = decoded(py, package)?;
        let pdk: Pdk = decoded(py, descriptor)?;
        let readings: PoolReadings = decoded(py, readings)?;
        let answers: Option<DescriptorAnswers> =
            answers.map(|bytes| decoded(py, bytes)).transpose()?;
        let empty = pdk_rust_proto::ledare::DescriptorSignoff::default();
        let filled = answers.as_ref().map(|a| Filled {
            answers: a.answers.as_option().unwrap_or(&empty),
            fills: a.fills.iter().collect(),
        });
        let read = || {
            let part = pool.call0().map_err(|e| sorted(py, e))?;
            let found = skeleton(py, &part, file).map_err(Fault::Pool)?;
            let fetch = move |reading: usize, device: usize| {
                fetched(py, &part, reading, device).map_err(Fault::Pool)
            };
            Ok((found, fetch))
        };
        let head = &readings;
        // Read within the Python's `try`, as the pool is.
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
        // Read before the Python's `try`, and so raised again whatever it
        // raises.
        let fills = filled.as_ref().map_or(&[][..], |f| &f.fills[..]);
        let record_of = |k: usize| -> Result<EstimatedFigure, Fault<PyErr>> {
            let Some(record) = &record else {
                return Ok(fills[k].clone());
            };
            let bytes: Vec<u8> = record
                .call1((k,))
                .and_then(|found| found.extract())
                .map_err(Fault::Pool)?;
            decoded(py, &bytes).map_err(Fault::Pool)
        };
        let late = Late {
            pool: read,
            dut: dut_of,
            record: record_of,
        };
        let report = signoff_voltages::measure_target(
            &package,
            &pdk,
            &readings,
            late,
            target,
            filled.as_ref(),
        )
        .map_err(|fault| raised(py, fault))?;
        Ok(encoded(py, &report))
    }

    /// Each device of `dut`, a circuit, as voltages.py's `placed` gives it.
    #[pyfunction]
    fn placed(py: Python<'_>, dut: &[u8]) -> PyResult<Vec<PlacedTuple>> {
        let dut: Package = decoded(py, dut)?;
        let found = signoff_voltages::placed(&dut).map_err(|e| raise(py, e))?;
        Ok(found
            .into_iter()
            .map(|p| {
                (
                    p.flat,
                    p.instances,
                    p.device.encode_to_vec(),
                    p.nets.iter().map(|(t, n)| (t.clone(), n.clone())).collect(),
                )
            })
            .collect())
    }

    /// The junctions that `dut` states its circuits may forward-bias, each
    /// by its item, with why.
    #[pyfunction]
    fn forward_biased(py: Python<'_>, dut: &[u8]) -> PyResult<Vec<(String, String)>> {
        let dut: Package = decoded(py, dut)?;
        let found = signoff_voltages::forward_biased(&dut).map_err(|e| raise(py, e))?;
        Ok(found.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
    }

    /// The figure that holds each of `device`'s quantities, of `limits`.
    #[pyfunction]
    fn figures<'py>(
        py: Python<'py>,
        limits: &[u8],
        device: &[u8],
    ) -> PyResult<Vec<(&'static str, Bound<'py, PyBytes>)>> {
        let limits: VoltageFigures = decoded(py, limits)?;
        let device: Device = decoded(py, device)?;
        let found = signoff_voltages::figures(&limits, &device).map_err(|f| raised_of(py, f))?;
        Ok(found.iter().map(|(q, f)| (*q, encoded(py, f))).collect())
    }

    /// `device`'s quantities at its terminals' voltages, `volts`.
    #[pyfunction]
    fn quantities(
        py: Python<'_>,
        device: &[u8],
        volts: Vec<(String, f64)>,
    ) -> PyResult<Vec<(&'static str, f64)>> {
        let device: Device = decoded(py, device)?;
        signoff_voltages::quantities(&device, &volts.into_iter().collect())
            .map_err(|f| raised_of(py, f))
    }

    /// How far beyond its figure each of `device`'s quantities may be at
    /// each time, of its terminals' voltages there, `volts`.
    #[pyfunction]
    fn tolerances(
        py: Python<'_>,
        device: &[u8],
        volts: Vec<(String, Vec<f64>)>,
        reltol: f64,
    ) -> PyResult<Vec<(&'static str, Vec<f64>)>> {
        let device: Device = decoded(py, device)?;
        signoff_voltages::tolerances(&device, &volts.into_iter().collect(), reltol)
            .map_err(|f| raised_of(py, f))
    }

    /// At each time, whether each of `quantity`'s two terminals puts it
    /// where it is.
    #[pyfunction]
    fn causing_terminals(
        py: Python<'_>,
        quantity: &str,
        volts: Vec<(String, Vec<f64>)>,
        supply_v: f64,
        reltol: f64,
    ) -> PyResult<(Vec<bool>, Vec<bool>)> {
        signoff_voltages::causing_terminals(
            quantity,
            &volts.into_iter().collect(),
            supply_v,
            reltol,
        )
        .map_err(|f| raised_of(py, f))
    }

    /// The time at which `excess` is above 0 over `times`.
    #[pyfunction]
    fn time_past(py: Python<'_>, times: Vec<f64>, excess: Vec<f64>) -> PyResult<f64> {
        signoff_voltages::time_past(&times, &excess).map_err(|f| raised_of(py, f))
    }

    /// `found`, a finding, held to `figure`: the finding as `held` left
    /// it, and what it raised, where it raised, after what it had recorded,
    /// as the Python's raised it.
    #[pyfunction]
    fn held<'py>(
        py: Python<'py>,
        found: &[u8],
        figure: &[u8],
        what: &str,
        beyond_v: f64,
        source: &str,
    ) -> PyResult<(Bound<'py, PyBytes>, Option<Py<PyAny>>)> {
        let mut found: VoltageFinding = decoded(py, found)?;
        let figure: VoltageFigure = decoded(py, figure)?;
        let error = signoff_voltages::held(&mut found, &figure, what, beyond_v, source)
            .err()
            .map(|f| raised_of(py, f).into_value(py).into_any());
        Ok((encoded(py, &found), error))
    }

    /// Part 1, of `devices` at `supply_v`.
    #[pyfunction]
    fn supply_findings<'py>(
        py: Python<'py>,
        limits: &[u8],
        devices: Vec<Vec<u8>>,
        supply_v: f64,
        source: &str,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let limits: VoltageFigures = decoded(py, limits)?;
        let devices: Vec<Device> = devices
            .iter()
            .map(|d| decoded(py, d))
            .collect::<PyResult<_>>()?;
        let all: Vec<&Device> = devices.iter().collect();
        let found = signoff_voltages::supply_findings(&limits, &all, supply_v, source)
            .map_err(|f| raised_of(py, f))?;
        Ok(findings(py, &found))
    }

    /// Part 2, of `devices` at the DC states of `part`, the readings'
    /// voltages.
    #[pyfunction]
    fn terminal_findings<'py>(
        py: Python<'py>,
        limits: &[u8],
        devices: Vec<PlacedTuple>,
        part: &[u8],
        supplies: Vec<(String, f64)>,
        source: &str,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let limits: VoltageFigures = decoded(py, limits)?;
        let devices = placed_of(py, devices)?;
        let (read, _) = voltages_of(py, part)?;
        let found = signoff_voltages::terminal_findings(
            &limits,
            &devices,
            &read.states,
            &supplies_of(supplies),
            source,
        )
        .map_err(|f| raised_of(py, f))?;
        Ok(findings(py, &found))
    }

    /// Part 3, of `devices` over the periods of `part`, the readings'
    /// voltages.
    #[pyfunction]
    fn transient_findings<'py>(
        py: Python<'py>,
        limits: &[u8],
        devices: Vec<PlacedTuple>,
        part: &[u8],
        supplies: Vec<(String, f64)>,
        source: &str,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let limits: VoltageFigures = decoded(py, limits)?;
        let devices = placed_of(py, devices)?;
        let (read, message) = voltages_of(py, part)?;
        let fetch = |reading: usize, device: usize| -> Result<Terminals, Fault> {
            Ok(signoff_readings::device(&message, reading, device))
        };
        let found = signoff_voltages::transient_findings(
            &limits,
            &devices,
            &read.periods,
            &fetch,
            &supplies_of(supplies),
            source,
        )
        .map_err(|f| raised_of(py, f))?;
        Ok(findings(py, &found))
    }

    /// Parts 1 to 3 of `devices`, the readings' voltages that `read()`
    /// gives read where part 1 has held the supply.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    #[pyfunction]
    fn measure_devices<'py>(
        py: Python<'py>,
        own: &[u8],
        limits: &[u8],
        devices: Vec<PlacedTuple>,
        read: Bound<'py, PyAny>,
        supply_v: f64,
        supplies: Vec<(String, f64)>,
        source: &str,
    ) -> PyResult<(
        Vec<Bound<'py, PyBytes>>,
        Vec<Bound<'py, PyBytes>>,
        Vec<Bound<'py, PyBytes>>,
    )> {
        let own: VoltageFigures = decoded(py, own)?;
        let limits: VoltageFigures = decoded(py, limits)?;
        let devices = placed_of(py, devices)?;
        let reader = || {
            let bytes: Vec<u8> = read
                .call0()
                .and_then(|b| b.extract())
                .map_err(Fault::Pool)?;
            let (found, message) = voltages_of(py, &bytes).map_err(Fault::Pool)?;
            let fetch = move |reading: usize, device: usize| -> Result<Terminals, Fault<PyErr>> {
                Ok(signoff_readings::device(&message, reading, device))
            };
            Ok((found, fetch))
        };
        let found = signoff_voltages::measure_devices(
            &own,
            &limits,
            &devices,
            reader,
            supply_v,
            &supplies_of(supplies),
            source,
        )
        .map_err(|f| raised(py, f))?;
        Ok((
            findings(py, &found.supplies),
            findings(py, &found.terminals),
            findings(py, &found.transients),
        ))
    }

    /// The class and polarity of the MOSFET whose junction with its body is
    /// `diode_class`'s own, on the PDK of `descriptor`.
    #[pyfunction]
    fn junction(
        py: Python<'_>,
        descriptor: &[u8],
        diode_class: &str,
    ) -> PyResult<(String, &'static str)> {
        let pdk: Pdk = decoded(py, descriptor)?;
        signoff_voltages::junction(&pdk, diode_class).map_err(|f| raised_of(py, f))
    }
}
