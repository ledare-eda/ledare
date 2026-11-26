//! `ledare.signoff.high_voltage_wells._high_voltage_wells`: the high-voltage
//! wells' check's measuring, of the crate `signoff_high_voltage_wells`,
//! which high_voltage_wells.py gives (proposals/layout_in_rust.md, step
//! 16e): `measure`, the report of a block, of its cells, its circuit, the
//! PDK's descriptor, its answer to the hazard and its readings, each as
//! protobuf wrote it, its readings' pool's part read by a callable where the
//! check reads it. The live cell crosses as plain flat data, once: its
//! shapes, flat, of the layers that the check reads, as `Cell.flat` gives
//! them, and its nets' table, as cell.py's `Nets` keeps it (decided in
//! 15h), not as a library, which a live cell of two cells of one name
//! can't be. What the check refused it raises as the Python raised it, of its
//! class and words, its own refusals as `HighVoltageWellsError`; what
//! reading the pool raised, as it raised it.

#[pyo3::pymodule]
mod _high_voltage_wells {
    use std::borrow::Cow;

    use buffa::{DecodeOptions, Message, MessageName};
    use circuit_rust_proto::ledare::Package;
    use geometry::Rect;
    use high_voltage_well_rule_rust_proto::ledare::HighVoltageWellRule;
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::{
        PyIndexError, PyKeyError, PyOverflowError, PyRecursionError, PyValueError,
        PyZeroDivisionError,
    };
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use readings_rust_proto::ledare::PoolReadings;
    use readings_rust_proto::ledare::pool_readings::{CycledDevice, Held};
    use signoff_devices::{Placed, Terminals};
    use signoff_high_voltage_wells::{
        Drawn, Fault, Flat, FlatShape, Late, NetNames, NetTable, Peak, Well,
    };
    use signoff_readings::{
        At, Class, Dict, PartMeasured, PartReading, PoolPart, Raised, Readings,
    };
    use signoff_rust_proto::ledare::HighVoltageWells;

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

    /// What the check refused, as the Python raised it: its own refusal a
    /// `HighVoltageWellsError`, high_voltage_wells.py's.
    fn refused(py: Python<'_>, fault: Fault) -> PyErr {
        match fault {
            Fault::Reported(words) => own(py, words),
            Fault::Raised(found) => raise(py, found),
            Fault::Pool(never) => match never {},
        }
    }

    fn own(py: Python<'_>, words: String) -> PyErr {
        match py
            .import("ledare.signoff.high_voltage_wells.high_voltage_wells")
            .and_then(|m| m.getattr("HighVoltageWellsError"))
            .and_then(|class| class.call1((words,)))
        {
            Ok(error) => PyErr::from_value(error),
            Err(error) => error,
        }
    }

    /// What the check reads of `part`, the readings' pool's part as
    /// Python's message: its voltages, each DC state's values and each
    /// period's times and devices' names, but no period's waveforms, which
    /// `fetched` reads of it where the check reads them.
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

    /// The voltages of the `device`th device of `part`'s `reading`th
    /// reading of its voltages, a period's, encoded and decoded alone.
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
    /// `ERRORS` or a `HighVoltageWellsError`, its report's `error`;
    /// anything else raised again.
    fn sorted(py: Python<'_>, error: PyErr) -> Fault<PyErr> {
        let reported = (|| -> PyResult<bool> {
            let errors = py
                .import("ledare.signoff.pool_measuring")?
                .getattr("ERRORS")?;
            let own = py
                .import("ledare.signoff.high_voltage_wells.high_voltage_wells")?
                .getattr("HighVoltageWellsError")?;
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

    /// A device of the block's flat netlist as high_voltage_wells.py's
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

    /// A rectangle as it crosses, its edges.
    type Edges = (i64, i64, i64, i64);

    fn rect((x0, y0, x1, y1): Edges) -> Rect {
        Rect::new(x0, y0, x1, y1)
    }

    fn edges(r: &Rect) -> Edges {
        (r.x0, r.y0, r.x1, r.y1)
    }

    /// A well as it crosses: its shapes' edges and its net.
    type WellTuple = (Vec<Edges>, String);

    fn well_of((rects, net): WellTuple) -> Well {
        Well {
            rects: rects.into_iter().map(rect).collect(),
            net,
        }
    }

    /// A shape of the live cell, flat, as it crosses: its layer, its
    /// rectangle's edges, the path of the cell that it is in and its net.
    type ShapeTuple = (String, Edges, String, String);

    /// The live cell's shapes as they cross, of the top cell `name`.
    fn flat_of(name: String, shapes: Vec<ShapeTuple>) -> Flat {
        Flat {
            name,
            shapes: shapes
                .into_iter()
                .map(|(layer, edges, path, net)| FlatShape {
                    layer,
                    path,
                    rect: rect(edges),
                    net,
                })
                .collect(),
        }
    }

    /// cell.py's `Nets` of the live cell as it crosses: each visited path,
    /// its ports' nets and its prefix.
    type NamesTuple = (String, Vec<(String, String)>, String);

    /// high_voltage_wells.py's `well_count` of the live cell's shapes.
    #[pyfunction]
    fn well_count(name: String, shapes: Vec<ShapeTuple>) -> usize {
        signoff_high_voltage_wells::well_count(&flat_of(name, shapes))
    }

    /// high_voltage_wells.py's `wells` of the live cell's shapes and its
    /// nets: each well's shapes and net.
    #[pyfunction]
    fn wells(
        py: Python<'_>,
        name: String,
        shapes: Vec<ShapeTuple>,
        names: Vec<NamesTuple>,
        layer: &str,
    ) -> PyResult<Vec<WellTuple>> {
        let flat = flat_of(name, shapes);
        let nets = NetTable::new(names);
        let found =
            signoff_high_voltage_wells::wells(&flat, &nets, layer).map_err(|f| refused(py, f))?;
        Ok(found
            .into_iter()
            .map(|w| (w.rects.iter().map(edges).collect(), w.net))
            .collect())
    }

    /// high_voltage_wells.py's `covered` of a well's shapes and the
    /// marker's, each of `markers`, an iterator, pulled where the check
    /// subtracts it, none once the well is covered, what pulling one raises
    /// raised.
    #[pyfunction]
    fn covered(rects: Vec<Edges>, markers: Bound<'_, PyAny>) -> PyResult<bool> {
        let rects: Vec<Rect> = rects.into_iter().map(rect).collect();
        let pulled = markers.try_iter()?.map(|marker| -> PyResult<Rect> {
            let marker = marker?;
            let side = |name: &str| -> PyResult<i64> { marker.getattr(name)?.extract() };
            Ok(Rect::new(
                side("x0")?,
                side("y0")?,
                side("x1")?,
                side("y1")?,
            ))
        });
        signoff_high_voltage_wells::covered_by(&rects, pulled)
    }

    /// The block's terminals on the cell's nets, of the extension's
    /// arguments.
    fn on_nets_of<'d>(
        py: Python<'_>,
        names: Vec<NamesTuple>,
        devices: &'d [Placed],
    ) -> PyResult<Vec<signoff_high_voltage_wells::OnNet<'d>>> {
        signoff_high_voltage_wells::on_nets(&NetTable::new(names), devices)
            .map_err(|e| raise(py, e))
    }

    /// high_voltage_wells.py's `net_voltages`, of the live cell's nets and
    /// `volts`, a DC state's voltages, the only reading of the readings
    /// `volts`: each net and its voltage, in their order.
    #[pyfunction]
    fn net_voltages(
        py: Python<'_>,
        names: Vec<NamesTuple>,
        devices: Vec<FlatTuple>,
        volts: &[u8],
    ) -> PyResult<Vec<(String, f64)>> {
        let devices = placed_of(py, devices)?;
        let on = on_nets_of(py, names, &devices)?;
        let part: PoolReadings = decoded(py, volts)?;
        let read = signoff_readings::voltages(PoolPart::of(&part)).map_err(|e| raise(py, e))?;
        let empty = signoff_readings::Voltages::default();
        let held = read.states.values().next().unwrap_or(&empty);
        let found = signoff_high_voltage_wells::net_voltages(&on, held);
        Ok(found.iter().map(|(n, v)| (n.clone(), *v)).collect())
    }

    /// high_voltage_wells.py's `net_peaks`, of the live cell's nets and
    /// `period`, the only reading of the readings `period`, an activity's:
    /// each net, its peak and how far into the period it is, in their
    /// order.
    #[pyfunction]
    fn net_peaks(
        py: Python<'_>,
        names: Vec<NamesTuple>,
        devices: Vec<FlatTuple>,
        period: &[u8],
    ) -> PyResult<Vec<(String, f64, f64)>> {
        let devices = placed_of(py, devices)?;
        let on = on_nets_of(py, names, &devices)?;
        let part: PoolReadings = decoded(py, period)?;
        let read = signoff_readings::voltages(PoolPart::of(&part)).map_err(|e| raise(py, e))?;
        let Some(cycled) = read.periods.values().next() else {
            return Ok(Vec::new());
        };
        let fetch = |reading: usize, device: usize| -> Result<Terminals, Fault> {
            Ok(signoff_readings::device(&part, reading, device))
        };
        let found = signoff_high_voltage_wells::net_peaks(&on, cycled, &fetch)
            .map_err(|f| refused(py, f))?;
        Ok(found
            .iter()
            .map(|(n, p)| (n.clone(), p.volts, p.into_s))
            .collect())
    }

    /// A DC state's or a period's nets as they cross: where, by state and
    /// condition, and each net's voltage, and over a period how far in.
    type StateTuple = (String, String, Vec<(String, f64)>);
    type PeriodTuple = (String, String, Vec<(String, f64, f64)>);

    /// high_voltage_wells.py's `findings`: each finding's bytes.
    #[pyfunction]
    fn findings<'py>(
        py: Python<'py>,
        rule: &[u8],
        found_wells: Vec<WellTuple>,
        markers: Vec<Edges>,
        states: Vec<StateTuple>,
        periods: Vec<PeriodTuple>,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let rule: HighVoltageWellRule = decoded(py, rule)?;
        let found_wells: Vec<Well> = found_wells.into_iter().map(well_of).collect();
        let markers: Vec<Rect> = markers.into_iter().map(rect).collect();
        let at = |state: String, condition: String| At { state, condition };
        let states: Vec<(At, Dict<String, f64>)> = states
            .into_iter()
            .map(|(s, c, nets)| (at(s, c), nets.into_iter().collect()))
            .collect();
        let periods: Vec<(At, Dict<String, Peak>)> = periods
            .into_iter()
            .map(|(s, c, nets)| {
                let peaks = nets
                    .into_iter()
                    .map(|(n, volts, into_s)| (n, Peak { volts, into_s }))
                    .collect();
                (at(s, c), peaks)
            })
            .collect();
        let states: Vec<(&At, Dict<String, f64>)> =
            states.iter().map(|(a, d)| (a, d.clone())).collect();
        let periods: Vec<(&At, Dict<String, Peak>)> =
            periods.iter().map(|(a, d)| (a, d.clone())).collect();
        let found =
            signoff_high_voltage_wells::findings(&rule, &found_wells, &markers, &states, &periods)
                .map_err(|f| refused(py, f))?;
        Ok(found
            .iter()
            .map(|f| PyBytes::new(py, &f.encode_to_vec()))
            .collect())
    }

    /// high_voltage_wells.py's `at_scale`, of the conditions' scales: the
    /// indices of those at `scale`.
    #[pyfunction]
    fn at_scale(scales: Vec<f64>, scale: f64) -> Vec<usize> {
        scales
            .iter()
            .enumerate()
            .filter(|(_, s)| signoff_high_voltage_wells::isclose(**s, scale))
            .map(|(k, _)| k)
            .collect()
    }

    /// The live cell, as it crosses: its shapes, flat, of the layers that
    /// the check reads, and what gives its nets' table, called where the
    /// check names a net, what it raises sorted as the pool's is.
    struct Live<'py> {
        py: Python<'py>,
        flat: Flat,
        names: Bound<'py, PyAny>,
    }

    impl<'py> Drawn<PyErr> for Live<'py> {
        fn flat(&self, layers: &[&str]) -> Result<Flat, Fault<PyErr>> {
            Ok(Flat {
                name: self.flat.name.clone(),
                shapes: self
                    .flat
                    .shapes
                    .iter()
                    .filter(|s| layers.contains(&s.layer.as_str()))
                    .cloned()
                    .collect(),
            })
        }

        fn nets(&self) -> Result<Box<dyn NetNames + '_>, Fault<PyErr>> {
            let found = self.names.call0().map_err(|e| sorted(self.py, e))?;
            let table: Vec<NamesTuple> = found.extract().map_err(Fault::Pool)?;
            Ok(Box::new(NetTable::new(table)))
        }
    }

    /// The report that `target`'s action writes of the live cell, its
    /// shapes, flat (`name`, `shapes`), and its nets' table, which
    /// `names()` gives, the layout of `package`, a circuit, on the PDK of
    /// `descriptor`, which
    /// answers the hazard by `answer`, of `readings`, the readings without
    /// their pool's part, which `pool()` gives as Python's message where
    /// the check reads it, a file's (`file`) or read in process
    /// (high_voltage_wells.py's `measure_target`). Of readings read in
    /// process, `readings` are without their block under test too, which
    /// `dut()` gives as its bytes, or None where they have none, where the
    /// check reads it.
    #[allow(clippy::too_many_arguments)]
    #[pyfunction]
    #[pyo3(signature = (name, shapes, names, package, descriptor, answer, readings, pool, file, target, dut=None))]
    fn measure<'py>(
        py: Python<'py>,
        name: String,
        shapes: Vec<ShapeTuple>,
        names: Bound<'py, PyAny>,
        package: &[u8],
        descriptor: &[u8],
        answer: &[u8],
        readings: &[u8],
        pool: Bound<'py, PyAny>,
        file: bool,
        target: &str,
        dut: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let drawn = Live {
            py,
            flat: flat_of(name, shapes),
            names,
        };
        let package: Package = decoded(py, package)?;
        let pdk: Pdk = decoded(py, descriptor)?;
        let answer: HighVoltageWells = decoded(py, answer)?;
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
        let report = signoff_high_voltage_wells::measure_target(
            &drawn, &package, &pdk, &answer, &readings, late, target,
        )
        .map_err(|fault| match fault {
            Fault::Reported(words) => own(py, words),
            Fault::Raised(found) => raise(py, found),
            Fault::Pool(error) => error,
        })?;
        Ok(PyBytes::new(py, &report.encode_to_vec()))
    }
}
