//! `ledare.signoff.hot_carriers._hot_carriers`: the hot carrier check's
//! measuring, of the crate `signoff_hot_carriers`, which hot_carriers.py
//! gives (proposals/layout_in_rust.md, step 16f): `measure`, the report of
//! a block, of its circuit, the PDK's descriptor, its answers filled from
//! Ledare's estimates and its readings, each as protobuf wrote it, its
//! readings' pool's part and its channels each read by a callable where the
//! check reads it, and each fill's record where the check puts it in words.
//! What the check refused it raises as the Python raised it, of its class
//! and words, its own refusals as `HotCarriersError`; what reading a pool
//! raised, as it raised it.

#[pyo3::pymodule]
mod _hot_carriers {
    use std::borrow::Cow;
    use std::collections::HashSet;

    use buffa::{DecodeOptions, Message, MessageName};
    use channel_readings_rust_proto::ledare::HotCarriersReadings;
    use circuit_rust_proto::ledare::{Mosfet, Package};
    use estimated_figure_rust_proto::ledare::EstimatedFigure;
    use hot_carriers_report_rust_proto::ledare::{HotCarrierDevice, HotCarrierPoint};
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::{
        PyIndexError, PyKeyError, PyOverflowError, PyRecursionError, PyValueError,
        PyZeroDivisionError,
    };
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use readings_rust_proto::ledare::PoolReadings;
    use readings_rust_proto::ledare::pool_readings::Held;
    use signoff_devices::Placed;
    use signoff_hot_carriers::{
        Channels, Drain, Fault, Filled, HotReadings, Late, Nd, Period, Values,
    };
    use signoff_readings::{
        At, Class, Currents, Dict, PartMeasured, PartReading, PoolPart, Raised, Readings,
    };
    use signoff_rust_proto::ledare::{HotCarrierFigures, Signoff};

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

    /// hot_carriers.py's `HotCarriersError` of `words`.
    fn own(py: Python<'_>, words: String) -> PyErr {
        match py
            .import("ledare.signoff.hot_carriers.hot_carriers")
            .and_then(|m| m.getattr("HotCarriersError"))
            .and_then(|class| class.call1((words,)))
        {
            Ok(error) => PyErr::from_value(error),
            Err(error) => error,
        }
    }

    /// What the check refused, as the Python raised it.
    fn refused(py: Python<'_>, fault: Fault) -> PyErr {
        match fault {
            Fault::Reported(words) => own(py, words),
            Fault::Raised(found) => raise(py, found),
            Fault::Pool(never) => match never {},
        }
    }

    /// `error`, which a callable of the readings raised in process, as the
    /// Python's `measure_target` took it: what it reports, of
    /// pool_measuring.py's `ERRORS` or a `HotCarriersError`, its report's
    /// `error`; anything else raised again.
    fn sorted(py: Python<'_>, error: PyErr) -> Fault<PyErr> {
        let reported = (|| -> PyResult<bool> {
            let errors = py
                .import("ledare.signoff.pool_measuring")?
                .getattr("ERRORS")?;
            let own = py
                .import("ledare.signoff.hot_carriers.hot_carriers")?
                .getattr("HotCarriersError")?;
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

    /// Readings of `part`, the pool's part as Python's message, as
    /// `PoolPart` keeps them: each DC state's values, and of each period
    /// nothing, which the check doesn't read.
    fn part_readings(py: Python<'_>, readings: Bound<'_, PyAny>) -> PyResult<Vec<PartReading>> {
        let mut found = Vec::new();
        for reading in readings.try_iter()? {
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
                Some("cycled") => PartMeasured::Cycled {
                    times: Vec::new(),
                    devices: Vec::new(),
                },
                _ => PartMeasured::Unset,
            };
            found.push(PartReading {
                state: reading.getattr("state")?.extract()?,
                condition: reading.getattr("condition")?.extract()?,
                measured,
            });
        }
        Ok(found)
    }

    /// What the check reads of `part`, the readings' pool's part as
    /// Python's message: its currents and its voltages, each DC state's.
    fn skeleton(py: Python<'_>, part: &Bound<'_, PyAny>, file: bool) -> PyResult<PoolPart> {
        let text = |name: &str| -> PyResult<String> { part.getattr(name)?.extract() };
        Ok(PoolPart {
            file,
            read: part.getattr("read")?.extract()?,
            error: text("error")?,
            failure: text("failure")?,
            failure_type: text("failure_type")?,
            voltages: part_readings(py, part.getattr("voltages")?)?,
            currents: part_readings(py, part.getattr("currents")?)?,
        })
    }

    /// An activity's channels as they cross: where, by state and condition,
    /// its times, each MOSFET's current, and each one's terminals' voltages,
    /// each a NumPy array of doubles, C-contiguous, read of its buffer.
    type ChannelTuple<'py> = (
        String,
        String,
        Bound<'py, PyAny>,
        Vec<(String, Bound<'py, PyAny>)>,
        Vec<(String, Vec<(String, Bound<'py, PyAny>)>)>,
    );

    /// An array's values, read of its buffer into one vector in C order,
    /// not a list, and its shape, of any dimensions, as the Python held it.
    fn series(py: Python<'_>, array: &Bound<'_, PyAny>) -> PyResult<Nd<f64>> {
        // Of no dimensions, whose buffer gives no shape: its one value, and
        // whether it is NumPy's scalar, a float64 of `_array`'s, which NumPy
        // indexes in other words than an array of no dimensions.
        let scalar = array.is_instance(&py.import("numpy")?.getattr("generic")?)?;
        if scalar || array.getattr("ndim")?.extract::<usize>()? == 0 {
            return Ok(Nd {
                values: vec![array.call_method0("item")?.extract::<f64>()?],
                shape: Vec::new(),
                scalar,
            });
        }
        let buffer = pyo3::buffer::PyBuffer::<f64>::get(array)?;
        Ok(Nd::of(buffer.to_vec(py)?, buffer.shape().to_vec()))
    }

    /// `given`, the channels read in process as they cross, as the crate
    /// reads them: each series where it is in `arrays`, which the check
    /// fetches of it one device at a time (`Values::At`).
    fn channels_of<'py>(
        given: Vec<ChannelTuple<'py>>,
        arrays: &mut Vec<Bound<'py, PyAny>>,
    ) -> Dict<At, Channels> {
        let mut at = |array: Bound<'py, PyAny>| {
            arrays.push(array);
            Values::At(arrays.len() - 1)
        };
        let mut found = Dict::new();
        for (state, condition, times, amperes, volts) in given {
            let times = at(times);
            let mut currents = Dict::new();
            for (device, values) in amperes {
                currents.insert(device, at(values));
            }
            let mut terminals = Dict::new();
            for (device, of) in volts {
                let mut each = Dict::new();
                for (terminal, values) in of {
                    each.insert(terminal, at(values));
                }
                terminals.insert(device, each);
            }
            found.insert(
                At { state, condition },
                Channels {
                    times,
                    amperes: currents,
                    volts: terminals,
                },
            );
        }
        found
    }

    /// The channels of `message`, a file's readings as Python's message, as
    /// the crate reads them: their failure, and each period's reading,
    /// encoded and decoded alone, so that no copy of them all is held.
    fn file_channels(py: Python<'_>, message: &Bound<'_, PyAny>) -> PyResult<HotCarriersReadings> {
        let mut found = HotCarriersReadings {
            failure: message.getattr("failure")?.extract()?,
            failure_type: message.getattr("failure_type")?.extract()?,
            ..Default::default()
        };
        if !found.failure.is_empty() {
            return Ok(found);
        }
        for reading in message.getattr("channels")?.try_iter()? {
            let bytes = reading?.call_method0("SerializeToString")?;
            let bytes = bytes.cast::<PyBytes>()?.as_bytes();
            found.channels.push(decoded(py, bytes)?);
        }
        Ok(found)
    }

    /// A device of the block's flat netlist as hot_carriers.py's functions
    /// take it, by its flat name, the instances that place it and its
    /// device's bytes (operating_point.py's `flat_devices`).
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

    fn bytes_of<'py, M: Message>(py: Python<'py>, found: &M) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &found.encode_to_vec())
    }

    /// hot_carriers.py's `squares` of a MOSFET's bytes.
    #[pyfunction]
    fn squares(py: Python<'_>, mosfet: &[u8]) -> PyResult<f64> {
        let mosfet: Mosfet = decoded(py, mosfet)?;
        signoff_hot_carriers::squares(&mosfet).map_err(|e| raise(py, e))
    }

    /// hot_carriers.py's `kind` of a MOSFET's bytes.
    #[pyfunction]
    fn kind(py: Python<'_>, mosfet: &[u8]) -> PyResult<&'static str> {
        let mosfet: Mosfet = decoded(py, mosfet)?;
        Ok(signoff_hot_carriers::kind(&mosfet))
    }

    /// hot_carriers.py's `least_nm` of a descriptor's and a MOSFET's bytes.
    #[pyfunction]
    fn least_nm(py: Python<'_>, descriptor: &[u8], mosfet: &[u8]) -> PyResult<i64> {
        let pdk: Pdk = decoded(py, descriptor)?;
        let mosfet: Mosfet = decoded(py, mosfet)?;
        signoff_hot_carriers::least_nm(&pdk, &mosfet).map_err(|f| refused(py, f))
    }

    /// hot_carriers.py's `drain_figure`: whether the descriptor gives a
    /// figure or why it gives none, and that message's bytes.
    #[pyfunction]
    fn drain_figure<'py>(
        py: Python<'py>,
        descriptor: &[u8],
        mosfet: &[u8],
    ) -> PyResult<(bool, Bound<'py, PyBytes>)> {
        let pdk: Pdk = decoded(py, descriptor)?;
        let mosfet: Mosfet = decoded(py, mosfet)?;
        Ok(
            match signoff_hot_carriers::drain_figure(&pdk, &mosfet).map_err(|f| refused(py, f))? {
                Drain::Figure(figure) => (true, bytes_of(py, figure)),
                Drain::Unchecked(unchecked) => (false, bytes_of(py, unchecked)),
            },
        )
    }

    /// hot_carriers.py's `through` of the drain's and the source's currents.
    #[pyfunction]
    fn through(py: Python<'_>, drain: Array, source: Array) -> PyResult<Array> {
        let found =
            signoff_hot_carriers::through(&nd(drain), &nd(source)).map_err(|e| raise(py, e))?;
        Ok((found.values, found.shape))
    }

    /// An array as it crosses: its values in C order and its shape.
    type Array = (Vec<f64>, Vec<usize>);

    fn nd((values, shape): Array) -> Nd<f64> {
        Nd::of(values, shape)
    }

    /// A period as it crosses: where, its times, its current, its drain's
    /// and its source's voltages, and its reltol.
    type PeriodTuple = (String, String, Array, Array, Array, Array, f64);

    /// hot_carriers.py's `frontier`: each point's bytes.
    #[pyfunction]
    fn frontier<'py>(
        py: Python<'py>,
        periods: Vec<PeriodTuple>,
        sign: f64,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let ats: Vec<At> = periods
            .iter()
            .map(|(state, condition, ..)| At {
                state: state.clone(),
                condition: condition.clone(),
            })
            .collect();
        let read: Vec<Period<'_>> = periods
            .into_iter()
            .zip(&ats)
            .map(
                |((_, _, times, current, drain_v, source_v, reltol), at)| Period {
                    at,
                    times: nd(times),
                    current: nd(current),
                    drain_v: nd(drain_v),
                    source_v: nd(source_v),
                    reltol,
                },
            )
            .collect();
        let found = signoff_hot_carriers::frontier(&read, sign).map_err(|e| raise(py, e))?;
        Ok(found.iter().map(|p| bytes_of(py, p)).collect())
    }

    fn points(py: Python<'_>, way: Vec<Vec<u8>>) -> PyResult<Vec<HotCarrierPoint>> {
        way.iter().map(|p| decoded(py, p)).collect()
    }

    /// hot_carriers.py's `worst`: the index of the way's point, or None.
    #[pyfunction]
    fn worst(py: Python<'_>, way: Vec<Vec<u8>>, floor_ua: f64) -> PyResult<Option<usize>> {
        let way = points(py, way)?;
        Ok(signoff_hot_carriers::worst(&way, floor_ua).map(|found| {
            way.iter()
                .position(|p| std::ptr::eq(p, found))
                .expect("its own")
        }))
    }

    /// hot_carriers.py's `held`: the finding's bytes.
    #[pyfunction]
    #[pyo3(signature = (item, point, limit_v))]
    fn held<'py>(
        py: Python<'py>,
        item: &str,
        point: Option<Vec<u8>>,
        limit_v: f64,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let point: Option<HotCarrierPoint> = point.map(|p| decoded(py, &p)).transpose()?;
        Ok(bytes_of(
            py,
            &signoff_hot_carriers::held(item, point.as_ref(), limit_v),
        ))
    }

    /// hot_carriers.py's `drain_finding`: the finding's bytes.
    #[pyfunction]
    fn drain_finding<'py>(
        py: Python<'py>,
        device: &[u8],
        limit_v: f64,
        item: &str,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let device: HotCarrierDevice = decoded(py, device)?;
        Ok(bytes_of(
            py,
            &signoff_hot_carriers::drain_finding(&device, limit_v, item),
        ))
    }

    /// hot_carriers.py's `bidirectional_finding`: the finding's bytes.
    #[pyfunction]
    fn bidirectional_finding<'py>(
        py: Python<'py>,
        device: &[u8],
        limit_v: f64,
        item: &str,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let device: HotCarrierDevice = decoded(py, device)?;
        Ok(bytes_of(
            py,
            &signoff_hot_carriers::bidirectional_finding(&device, limit_v, item),
        ))
    }

    /// hot_carriers.py's `mosfets`: each MOSFET's index and item.
    #[pyfunction]
    fn mosfets(py: Python<'_>, devices: Vec<FlatTuple>) -> PyResult<Vec<(usize, String)>> {
        let devices = placed_of(py, devices)?;
        Ok(signoff_hot_carriers::mosfets(&devices)
            .into_iter()
            .map(|(k, item, _)| (k, item))
            .collect())
    }

    /// hot_carriers.py's `stated`: the stated devices' items.
    #[pyfunction]
    fn stated(py: Python<'_>, package: &[u8], top: &str) -> PyResult<Vec<String>> {
        let package: Package = decoded(py, package)?;
        let found = signoff_hot_carriers::stated(&package, top).map_err(|e| raise(py, e))?;
        Ok(found.into_iter().collect())
    }

    /// hot_carriers.py's `held_by`: the fields of the findings held.
    #[pyfunction]
    fn held_by(py: Python<'_>, device: &[u8]) -> PyResult<Vec<&'static str>> {
        let device: HotCarrierDevice = decoded(py, device)?;
        Ok(signoff_hot_carriers::held_names(&device))
    }

    /// The readings' DC states' values, of `found`, readings of the pool's
    /// `which` part, "currents" or "voltages".
    fn states_of(
        py: Python<'_>,
        found: &[u8],
        voltages: bool,
    ) -> PyResult<Dict<At, signoff_readings::Voltages>> {
        let part: PoolReadings = decoded(py, found)?;
        let part = PoolPart::of(&part);
        if voltages {
            Ok(signoff_readings::voltages(part)
                .map_err(|e| raise(py, e))?
                .states)
        } else {
            let read = signoff_readings::currents(part).map_err(|e| raise(py, e))?;
            let mut found = Dict::new();
            for (at, values) in read.iter() {
                if let Currents::Held(values) = values {
                    found.insert(at.clone(), values.clone());
                }
            }
            Ok(found)
        }
    }

    /// hot_carriers.py's `device_findings`, of `currents` and `voltages`,
    /// readings of the pool's currents and voltages at the DC states, and
    /// `channels`: each device's bytes, and how many are longer.
    #[allow(clippy::too_many_arguments)]
    #[pyfunction]
    fn device_findings<'py>(
        py: Python<'py>,
        descriptor: &[u8],
        limits: &[u8],
        devices: Vec<FlatTuple>,
        currents: &[u8],
        voltages: &[u8],
        channels: Vec<ChannelTuple<'py>>,
        states: Vec<String>,
        aging_critical: Vec<String>,
    ) -> PyResult<(Vec<Bound<'py, PyBytes>>, i32)> {
        let pdk: Pdk = decoded(py, descriptor)?;
        let limits: HotCarrierFigures = decoded(py, limits)?;
        let devices = placed_of(py, devices)?;
        let held = states_of(py, currents, false)?;
        let volts = states_of(py, voltages, true)?;
        let mut arrays = Vec::new();
        let channels = channels_of(channels, &mut arrays);
        let fetch = |k: usize| -> Result<Nd<f64>, Fault<PyErr>> {
            series(py, &arrays[k]).map_err(Fault::Pool)
        };
        let readings = HotReadings {
            currents: held.iter().collect(),
            voltages: &volts,
            channels: &channels,
            fetch: &fetch,
        };
        let named: HashSet<String> = aging_critical.into_iter().collect();
        let (found, longer) = signoff_hot_carriers::device_findings(
            &pdk, &limits, &devices, &readings, &states, &named,
        )
        .map_err(|fault| match fault {
            Fault::Reported(words) => own(py, words),
            Fault::Raised(found) => raise(py, found),
            Fault::Pool(error) => error,
        })?;
        Ok((found.iter().map(|d| bytes_of(py, d)).collect(), longer))
    }

    /// The report that `target`'s action writes of `package`, a circuit, on
    /// the PDK of `descriptor`, whose answers, filled from Ledare's
    /// estimates, are `answers`, of which each fill is of a hazard of
    /// `hazards` and its record is `record(k)`'s bytes, of `readings`, the
    /// readings without their pools' parts: the pool's, which `pool()`
    /// gives as Python's message, a file's (`file`) or read in process, and
    /// the channels, which `channels()` gives, the file's as their
    /// readings' bytes or the in-process ones' as they cross, each where
    /// the check reads it (hot_carriers.py's `measure_target`). Of readings
    /// read in process, `readings` are without their block under test too,
    /// which `dut()` gives as its bytes, or None where they have none.
    #[allow(clippy::too_many_arguments)]
    #[pyfunction]
    #[pyo3(signature = (package, descriptor, answers, hazards, record, readings, pool, file, channels, target, dut=None))]
    fn measure<'py>(
        py: Python<'py>,
        package: &[u8],
        descriptor: &[u8],
        answers: &[u8],
        hazards: Vec<String>,
        record: Bound<'py, PyAny>,
        readings: &[u8],
        pool: Bound<'py, PyAny>,
        file: bool,
        channels: Bound<'py, PyAny>,
        target: &str,
        dut: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let package: Package = decoded(py, package)?;
        let pdk: Pdk = decoded(py, descriptor)?;
        let answers: Signoff = decoded(py, answers)?;
        let readings: PoolReadings = decoded(py, readings)?;
        let filled = Filled {
            answers: &answers,
            hazards: hazards.iter().map(String::as_str).collect(),
        };
        let read = || -> Result<PoolPart, Fault<PyErr>> {
            let part = pool.call0().map_err(|e| sorted(py, e))?;
            skeleton(py, &part, file).map_err(Fault::Pool)
        };
        let channels_read = || {
            let given = channels.call0().map_err(|e| sorted(py, e))?;
            let (message, values): (Option<Bound<'_, PyAny>>, Vec<ChannelTuple<'_>>) =
                given.extract().map_err(Fault::Pool)?;
            let mut arrays = Vec::new();
            let found = match message {
                Some(message) => {
                    let found = file_channels(py, &message).map_err(Fault::Pool)?;
                    signoff_hot_carriers::channels::of_file(found)?
                }
                None => channels_of(values, &mut arrays),
            };
            let fetch = move |k: usize| -> Result<Nd<f64>, Fault<PyErr>> {
                series(py, &arrays[k]).map_err(Fault::Pool)
            };
            Ok((found, fetch))
        };
        let record_of = |k: usize| -> Result<EstimatedFigure, Fault<PyErr>> {
            let bytes: Vec<u8> = record
                .call1((k,))
                .map_err(|e| sorted(py, e))?
                .extract()
                .map_err(Fault::Pool)?;
            decoded(py, &bytes).map_err(Fault::Pool)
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
            channels: channels_read,
            record: record_of,
        };
        let report =
            signoff_hot_carriers::measure_target(&package, &pdk, &filled, &readings, late, target)
                .map_err(|fault| match fault {
                    Fault::Reported(words) => own(py, words),
                    Fault::Raised(found) => raise(py, found),
                    Fault::Pool(error) => error,
                })?;
        Ok(bytes_of(py, &report))
    }
}
