//! `ledare.signoff.diode_bias._diode_bias`: the diode bias check's
//! measuring, of the crate `signoff_diode_bias`, which diode_bias.py gives
//! (proposals/layout_in_rust.md, step 16d): `measure`, the report of a
//! block, of its circuit, the PDK's descriptor, its answer to the hazard,
//! its readings and, where the action has them, its answers, each as
//! protobuf wrote it, its readings' pool's part read by a callable where
//! the check reads it. What the check refused it raises as the Python
//! raised it, of its class and words; what reading the pool raised, as it
//! raised it.

#[pyo3::pymodule]
mod _diode_bias {
    use std::borrow::Cow;

    use buffa::{DecodeOptions, Message, MessageName};
    use circuit_rust_proto::ledare::Package;
    use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
    use estimated_figure_rust_proto::ledare::EstimatedFigure;
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::{
        PyIndexError, PyKeyError, PyOverflowError, PyRecursionError, PyValueError,
        PyZeroDivisionError,
    };
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use readings_rust_proto::ledare::PoolReadings;
    use readings_rust_proto::ledare::pool_readings::{CycledDevice, Held};
    use signoff_diode_bias::Fault;
    use signoff_readings::{Class, PartMeasured, PartReading, PoolPart, Raised, Readings};
    use signoff_rust_proto::ledare::DiodeBias;
    use signoff_voltages::{Filled, Late, Terminals};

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
            // The electromigration check's, which these checks never raise.
            Class::AssertionError | Class::MemoryError | Class::RuntimeError => {
                of("builtins", raised.class.name())
            }
            Class::SymmetryError => of("ledare.circuit.symmetry", "SymmetryError"),
            Class::TechError => of("ledare.layout.tech", "TechError"),
        }
    }

    /// `bytes` decoded as `M`: a DecodeError where they don't decode.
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

    /// What a check reads of `part`, the readings' pool's part as Python's
    /// message, its periods' waveforms but where `fetched` reads them, as
    /// the voltage check's extension reads it.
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
    /// `ERRORS` or a `VoltagesError`, its report's `error`; anything else
    /// raised again.
    fn sorted(py: Python<'_>, error: PyErr) -> Fault<PyErr> {
        let reported = (|| -> PyResult<bool> {
            let errors = py
                .import("ledare.signoff.pool_measuring")?
                .getattr("ERRORS")?;
            let own = py
                .import("ledare.signoff.voltages.voltages")?
                .getattr("VoltagesError")?;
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
    /// on the PDK of `descriptor`, which answers the hazard by `answer`,
    /// of `readings`, the readings without their pool's part, which
    /// `pool()` gives as Python's message where the check reads it, a
    /// file's (`file`) or read in process, with `answers`, the
    /// descriptor's answers filled from Ledare's estimates, where given
    /// (diode_bias.py's `measure_target`). Of readings read in process,
    /// `readings` are without their block under test too, which `dut()`
    /// gives as its bytes, or None where they have none, where the check
    /// reads it; and of answers filled in process, each fill holds its
    /// hazard, figure and field, and `record(k)` gives the `k`th fill's
    /// whole record as its bytes, where the check puts it in words.
    #[allow(clippy::too_many_arguments)]
    #[pyfunction]
    #[pyo3(signature = (package, descriptor, answer, readings, pool, file, target, answers, dut=None, record=None))]
    fn measure<'py>(
        py: Python<'py>,
        package: &[u8],
        descriptor: &[u8],
        answer: &[u8],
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
        let answer: DiodeBias = decoded(py, answer)?;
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
        let fills = filled.as_ref().map_or(&[][..], |f| &f.fills[..]);
        let record_of = |k: usize| -> Result<EstimatedFigure, Fault<PyErr>> {
            let Some(record) = &record else {
                return Ok(fills[k].clone());
            };
            let bytes: Vec<u8> = record
                .call1((k,))
                .and_then(|found| found.extract())
                .map_err(|e| sorted(py, e))?;
            decoded(py, &bytes).map_err(Fault::Pool)
        };
        let late = Late {
            pool: read,
            dut: dut_of,
            record: record_of,
        };
        let report = signoff_diode_bias::measure_target(
            &package,
            &pdk,
            &answer,
            &readings,
            late,
            target,
            filled.as_ref(),
        )
        .map_err(|fault| match fault {
            Fault::Reported(words) => PyValueError::new_err(words),
            Fault::Raised(found) => raise(py, found),
            Fault::Pool(error) => error,
        })?;
        Ok(PyBytes::new(py, &report.encode_to_vec()))
    }
}
