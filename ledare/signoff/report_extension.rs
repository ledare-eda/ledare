//! `ledare.signoff._report`: the sign-off report action's program's
//! extension, of the crate `signoff_report`, which report.py calls, and
//! through which step 15 calls the checks' crates
//! (proposals/layout_in_rust.md, step 14a). A catalogue's answers cross as
//! what the report reads of each hazard, which hazards.py's `answered`
//! reads, each a hazard's name, the member of its `answer` that the
//! catalogue sets or `None`, and its unchecked reason; a report crosses as
//! `ledare.SignoffReport`'s bytes.
//!
//! The checks of the circuit (step 15a), each a crate in its package: a
//! circuit crosses as `ledare.Package`'s bytes, a hazard's answer as its
//! message's, the model bins as `ledare.ModelBins`', a cell's dummies as
//! `ledare.Device`s' bytes by its module, a diode class's junction as its
//! number by its cell, and the cells' guard rings as tuples of what each
//! cell records (`well_bias::Cell`); findings cross back as
//! `ledare.SignoffFinding`s' bytes. A check's own error is the class that
//! its module passes, `error`, in the crate's words; where the Python raised
//! a `KeyError`, a `ZeroDivisionError`, an `IndexError`, a `TypeError` or a
//! `ValueError`, that, in its words.
//!
//! The checks of the taps (step 15b): a finger crosses as its path, its
//! device, its direction and its rectangles, (x0, y0, x1, y1), a tap's
//! drawing as its rectangles, a cell's own taps by their nets, and the tap
//! distance's cells as what each records of its dummies, by the
//! instances' cells' indices (cell_tree.py); the tap distance measures a
//! run through the Python callable that it is given, with the run's own
//! `Rect` and a device class, which gives back what it measured.

#[pyo3::pymodule]
mod _report {
    use std::collections::HashMap;

    use buffa::{DecodeOptions, Message};
    use circuit_rust_proto::ledare::{Device, Package};
    use model_bins_rust_proto::ledare::ModelBins;
    use pyo3::exceptions::{
        PyAssertionError, PyIndexError, PyKeyError, PyOverflowError, PyRecursionError, PyTypeError,
        PyValueError, PyZeroDivisionError,
    };
    use pyo3::intern;
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyType};
    use report_rust_proto::ledare::SignoffFinding;
    use signoff_report::Answer;
    use signoff_rust_proto::ledare::{
        ButtedTaps, DeviceSizes, MosCapacitorArea, SpeedCriticalFanout, TapContacts, WellBias,
    };

    /// A hazard's answer as hazards.py's `answered` gives it.
    type Answered = (String, Option<String>, String);

    fn answers(answered: Vec<Answered>) -> Vec<Answer> {
        answered
            .into_iter()
            .map(|(hazard, member, reason)| Answer {
                hazard,
                member,
                reason,
            })
            .collect()
    }

    /// Each hazard of `answered` answered as unchecked, and its reason, in
    /// their order, the catalogue's.
    #[pyfunction]
    fn unchecked(answered: Vec<Answered>) -> Vec<(String, String)> {
        signoff_report::unchecked(&answers(answered))
            .into_iter()
            .map(|u| (u.hazard, u.reason))
            .collect()
    }

    /// The report of `cell` on `pdk`, whose whole catalogue answers each
    /// hazard as `answered` says, before any check adds its findings: its
    /// bytes.
    #[pyfunction]
    fn report<'py>(
        py: Python<'py>,
        cell: &str,
        pdk: &str,
        answered: Vec<Answered>,
    ) -> Bound<'py, PyBytes> {
        let report = signoff_report::report(cell, pdk, &answers(answered));
        PyBytes::new(py, &report.encode_to_vec())
    }

    /// `bytes` decoded as `M`, `what`'s, whose repeated fields may hold as
    /// many elements as a block's circuit has.
    fn decoded<M: Message>(bytes: &[u8], what: &str) -> PyResult<M> {
        let options = DecodeOptions::new().with_element_memory_limit(usize::MAX);
        options
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("{what} doesn't decode: {e}")))
    }

    fn findings<'py>(py: Python<'py>, found: &[SignoffFinding]) -> Vec<Bound<'py, PyBytes>> {
        found
            .iter()
            .map(|f| PyBytes::new(py, &f.encode_to_vec()))
            .collect()
    }

    fn missing(name: String) -> PyErr {
        PyKeyError::new_err(name)
    }

    /// The error of a module placed within itself, which the Python's
    /// recursion raised.
    fn recursion() -> PyErr {
        PyRecursionError::new_err("maximum recursion depth exceeded")
    }

    /// How Python reads a name's characters past ASCII as digits:
    /// `unicodedata.decimal`, `str.isdigit` and
    /// `sys.get_int_max_str_digits()`, each asked only where a name needs
    /// it, the first error that one raised held for the caller (`raised`).
    struct PythonDigits<'py> {
        py: Python<'py>,
        failed: std::cell::RefCell<Option<PyErr>>,
    }

    impl<'py> PythonDigits<'py> {
        fn new(py: Python<'py>) -> Self {
            PythonDigits {
                py,
                failed: std::cell::RefCell::new(None),
            }
        }

        fn held<T>(&self, result: PyResult<T>, otherwise: T) -> T {
            result.unwrap_or_else(|error| {
                self.failed.borrow_mut().get_or_insert(error);
                otherwise
            })
        }

        /// The first error that Python raised while it was asked.
        fn raised(&self) -> PyResult<()> {
            match self.failed.borrow_mut().take() {
                Some(error) => Err(error),
                None => Ok(()),
            }
        }
    }

    impl signoff_items::Digits for PythonDigits<'_> {
        fn decimal(&self, c: char) -> Option<u8> {
            let asked = (|| {
                self.py
                    .import("unicodedata")?
                    .getattr("decimal")?
                    .call1((c.to_string(), self.py.None()))?
                    .extract::<Option<u8>>()
            })();
            self.held(asked, None)
        }

        fn digit(&self, c: char) -> bool {
            let asked = pyo3::types::PyString::new(self.py, &c.to_string())
                .call_method0("isdigit")
                .and_then(|d| d.is_truthy());
            self.held(asked, false)
        }

        fn max_digits(&self) -> usize {
            let asked = (|| {
                self.py
                    .import("sys")?
                    .getattr("get_int_max_str_digits")?
                    .call0()?
                    .extract::<usize>()
            })();
            self.held(asked, 0)
        }
    }

    /// The error that Python's `int` raises of `part`, which it refuses, in
    /// its words.
    fn not_an_int(py: Python<'_>, part: String) -> PyErr {
        match py
            .import("builtins")
            .and_then(|b| b.getattr("int")?.call1((part,)))
        {
            Err(error) => error,
            Ok(_) => PyValueError::new_err("a name's part that Python's int reads"),
        }
    }

    // The speed-critical fanout (speed_critical_fanout.py).

    fn fanout_error(error: &Bound<'_, PyType>, refused: speed_critical_fanout::Error) -> PyErr {
        use speed_critical_fanout::Error;
        match refused {
            Error::Spice(words) => PyErr::from_type(error.clone(), words),
            Error::Missing(name) => missing(name),
            Error::ZeroDivision => PyZeroDivisionError::new_err("division by zero"),
            Error::Recursion => recursion(),
            Error::NotAnInt(part) => not_an_int(error.py(), part),
        }
    }

    /// Each net that a module of `package` states speed-critical, by its
    /// item, with the devices whose gates it drives.
    #[pyfunction]
    fn fanout_nets(
        package: &[u8],
        error: Bound<'_, PyType>,
    ) -> PyResult<Vec<(String, Vec<String>)>> {
        let package: Package = decoded(package, "a circuit")?;
        let digits = PythonDigits::new(error.py());
        let nets = speed_critical_fanout::nets(&package, &digits);
        digits.raised()?;
        let nets = nets.map_err(|e| fanout_error(&error, e))?;
        Ok(nets.into_iter().map(|n| (n.item, n.devices)).collect())
    }

    /// The speed-critical fanout's findings of `package` by `hazard`.
    #[pyfunction]
    fn fanout_findings<'py>(
        py: Python<'py>,
        package: &[u8],
        hazard: &[u8],
        error: Bound<'py, PyType>,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let package: Package = decoded(package, "a circuit")?;
        let hazard: SpeedCriticalFanout = decoded(hazard, "an answer")?;
        let digits = PythonDigits::new(py);
        let found = speed_critical_fanout::findings(&package, &hazard, &digits);
        digits.raised()?;
        let found = found.map_err(|e| fanout_error(&error, e))?;
        Ok(findings(py, &found))
    }

    // The MOS capacitors (mos_capacitors.py).

    fn capacitor_error(
        error: &Bound<'_, PyType>,
        quantity_error: &Bound<'_, PyType>,
        refused: mos_capacitors::Error,
    ) -> PyErr {
        use mos_capacitors::Error;
        match refused {
            Error::Spice(words) => PyErr::from_type(error.clone(), words),
            Error::Missing(name) => missing(name),
            Error::Quantity(words) => PyErr::from_type(quantity_error.clone(), words),
            Error::ZeroDivision => PyZeroDivisionError::new_err("float division by zero"),
            Error::Recursion => recursion(),
        }
    }

    /// The dummies that each module's cell draws, as their bytes by its
    /// name.
    fn dummies(drawn: Vec<(String, Vec<Vec<u8>>)>) -> PyResult<mos_capacitors::Dummies> {
        let mut dummies = HashMap::new();
        for (module, devices) in drawn {
            let devices: PyResult<Vec<Device>> =
                devices.iter().map(|d| decoded(d, "a dummy")).collect();
            dummies.insert(module, devices?);
        }
        Ok(dummies)
    }

    /// Each MOSFET of `package` wired as a capacitor, with the cells'
    /// `drawn` dummies, by its item, with its gate area in um^2.
    #[pyfunction]
    fn capacitors(
        package: &[u8],
        drawn: Vec<(String, Vec<Vec<u8>>)>,
        error: Bound<'_, PyType>,
        quantity_error: Bound<'_, PyType>,
    ) -> PyResult<Vec<(String, f64)>> {
        let package: Package = decoded(package, "a circuit")?;
        let dummies = dummies(drawn)?;
        let found = mos_capacitors::capacitors(&package, &dummies)
            .map_err(|e| capacitor_error(&error, &quantity_error, e))?;
        Ok(found.into_iter().map(|c| (c.device, c.area_um2)).collect())
    }

    /// The MOS capacitors' finding of `package` by `hazard`, with the
    /// cells' `drawn` dummies.
    #[pyfunction]
    fn mos_capacitor_findings<'py>(
        py: Python<'py>,
        package: &[u8],
        hazard: &[u8],
        drawn: Vec<(String, Vec<Vec<u8>>)>,
        error: Bound<'py, PyType>,
        quantity_error: Bound<'py, PyType>,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let package: Package = decoded(package, "a circuit")?;
        let hazard: MosCapacitorArea = decoded(hazard, "an answer")?;
        let dummies = dummies(drawn)?;
        let found = mos_capacitors::findings(&package, &hazard, &dummies)
            .map_err(|e| capacitor_error(&error, &quantity_error, e))?;
        Ok(findings(py, &found))
    }

    /// An area in um^2 as the MOS capacitors' finding says it.
    #[pyfunction]
    fn mos_capacitor_area(um2: f64) -> String {
        mos_capacitors::area(um2)
    }

    // The device sizes (device_sizes.py).

    /// The device sizes' findings of `package` by `hazard` and the models'
    /// `bins`.
    #[pyfunction]
    fn device_size_findings<'py>(
        py: Python<'py>,
        package: &[u8],
        hazard: &[u8],
        bins: &[u8],
        error: Bound<'py, PyType>,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        use device_sizes::Error;
        let package: Package = decoded(package, "a circuit")?;
        let hazard: DeviceSizes = decoded(hazard, "an answer")?;
        let bins: ModelBins = decoded(bins, "the model bins")?;
        let found = device_sizes::findings(&package, &hazard, &bins).map_err(|e| match e {
            Error::Sizes(words) => PyErr::from_type(error.clone(), words),
            Error::Missing(name) => missing(name),
            Error::Unorderable => {
                PyTypeError::new_err("'<' not supported between instances of 'Device' and 'Device'")
            }
            Error::NoBins => PyIndexError::new_err("list index out of range"),
            Error::Recursion => recursion(),
        })?;
        Ok(findings(py, &found))
    }

    // The well bias (well_bias.py).

    fn bias_error(error: &Bound<'_, PyType>, refused: well_bias::Error) -> PyErr {
        use well_bias::Error;
        match refused {
            Error::Bias(words) => PyErr::from_type(error.clone(), words),
            Error::Missing(name) => missing(name),
            Error::Role(words) => PyValueError::new_err(words),
            Error::Recursion => recursion(),
        }
    }

    /// A guard ring as well_bias.py gives it: its name, its net, whether
    /// its taps are a well's, and the ring that it surrounds.
    type Ring = (String, String, bool, String);

    /// A cell as well_bias.py gives it: its name, its guard rings, its
    /// subcells' by their paths, and its instances by their names, with
    /// their cells' indices.
    type Cell = (
        String,
        Vec<Ring>,
        Vec<(String, Vec<Ring>)>,
        Vec<(String, usize)>,
    );

    fn cells(given: Vec<Cell>) -> PyResult<Vec<well_bias::Cell>> {
        let ring = |(name, net, well, around): Ring| well_bias::GuardRing {
            name,
            net,
            well,
            around,
        };
        let count = given.len();
        let cells: Vec<well_bias::Cell> = given
            .into_iter()
            .map(|(name, rings, subcells, instances)| well_bias::Cell {
                name,
                guard_rings: rings.into_iter().map(ring).collect(),
                subcells: subcells
                    .into_iter()
                    .map(|(path, rings)| (path, rings.into_iter().map(ring).collect()))
                    .collect(),
                instances,
            })
            .collect();
        if cells
            .iter()
            .flat_map(|c| &c.instances)
            .any(|(_, i)| *i >= count)
        {
            return Err(PyValueError::new_err(
                "an instance's cell isn't among the cells",
            ));
        }
        Ok(cells)
    }

    fn junctions(diodes: Vec<(String, i32)>) -> well_bias::Junctions {
        diodes.into_iter().collect()
    }

    /// The well bias's findings of the bodies of `package` by `hazard`, a
    /// diode's by its cell's junction in `diodes`.
    #[pyfunction]
    fn well_bias_findings<'py>(
        py: Python<'py>,
        package: &[u8],
        hazard: &[u8],
        diodes: Vec<(String, i32)>,
        error: Bound<'py, PyType>,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let package: Package = decoded(package, "a circuit")?;
        let hazard: WellBias = decoded(hazard, "an answer")?;
        let found = well_bias::findings(&package, &hazard, &junctions(diodes))
            .map_err(|e| bias_error(&error, e))?;
        Ok(findings(py, &found))
    }

    /// How many bodies of `package` the well bias holds.
    #[pyfunction]
    fn well_bias_held(
        package: &[u8],
        diodes: Vec<(String, i32)>,
        error: Bound<'_, PyType>,
    ) -> PyResult<usize> {
        let package: Package = decoded(package, "a circuit")?;
        well_bias::held(&package, &junctions(diodes)).map_err(|e| bias_error(&error, e))
    }

    /// A second ring as well_bias.py reads it: its item, whether its taps
    /// are a well's, the ring that it surrounds, its net, and the path of
    /// the module whose net it is.
    type SecondRing = (String, bool, String, String, Vec<String>);

    /// The second rings of `given`, the cells, of the caller's `modules`,
    /// each by its key with its bytes: each one's item, whether its taps
    /// are a well's, the ring that it surrounds, its net, and the path of
    /// the module whose net it is.
    #[pyfunction]
    fn well_bias_second_rings(
        given: Vec<Cell>,
        modules: Vec<(String, Vec<u8>)>,
        error: Bound<'_, PyType>,
    ) -> PyResult<Vec<SecondRing>> {
        let mut keyed: HashMap<String, circuit_rust_proto::ledare::Module> = HashMap::new();
        for (key, module) in modules {
            keyed.insert(key, decoded(&module, "a module")?);
        }
        let cells = cells(given)?;
        let rings = well_bias::second_rings(&cells, |name| keyed.get(name))
            .map_err(|e| bias_error(&error, e))?;
        Ok(rings
            .into_iter()
            .map(|r| (r.item, r.n_well, r.around, r.net, r.path))
            .collect())
    }

    /// The well bias's findings of the second rings of `given`, the cells,
    /// whose circuit is `package`, by `hazard`.
    #[pyfunction]
    fn well_bias_ring_findings<'py>(
        py: Python<'py>,
        given: Vec<Cell>,
        package: &[u8],
        hazard: &[u8],
        error: Bound<'py, PyType>,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let package: Package = decoded(package, "a circuit")?;
        let hazard: WellBias = decoded(hazard, "an answer")?;
        let cells = cells(given)?;
        let found = well_bias::ring_findings(&cells, &package, &hazard)
            .map_err(|e| bias_error(&error, e))?;
        Ok(findings(py, &found))
    }

    // The taps (tap_distance.py, tap_contacts.py, butted_taps.py).

    /// A rectangle as the Python gives it, (x0, y0, x1, y1).
    type Box4 = (i64, i64, i64, i64);

    fn rect((x0, y0, x1, y1): Box4) -> geometry::Rect {
        geometry::Rect { x0, y0, x1, y1 }
    }

    fn unrect(r: &geometry::Rect) -> Box4 {
        (r.x0, r.y0, r.x1, r.y1)
    }

    /// What a measure gives back: the furthest point's distance, x and y,
    /// the limit, and the space to an n-well and its reach, where a rule
    /// steps by it.
    type Measure = (f64, f64, f64, i64, Option<f64>, Option<i64>);

    /// A cell as cell_tree.py gives it of the tap distance: its name, its
    /// dummies by name with their classes, and its instances.
    type DummiesCell = (String, Vec<(String, String)>, Vec<(String, usize)>);

    fn index_checked<T>(cells: &[T], instances: impl Fn(&T) -> &[(String, usize)]) -> PyResult<()> {
        let count = cells.len();
        if cells.iter().flat_map(&instances).any(|(_, i)| *i >= count) {
            return Err(PyValueError::new_err(
                "an instance's cell isn't among the cells",
            ));
        }
        Ok(())
    }

    /// The device class of each MOSFET of the cells `given` and of each
    /// dummy that they report, of the circuit `package`, by its path and
    /// its name.
    #[pyfunction]
    fn tap_distance_classes(
        given: Vec<DummiesCell>,
        package: &[u8],
    ) -> PyResult<Vec<((String, String), String)>> {
        let package: Package = decoded(package, "a circuit")?;
        let cells: Vec<tap_distance::Cell> = given
            .into_iter()
            .map(|(name, dummies, instances)| tap_distance::Cell {
                name,
                dummies,
                instances,
            })
            .collect();
        index_checked(&cells, |c| &c.instances)?;
        let found = tap_distance::classes(&cells, &package).map_err(|_| recursion())?;
        Ok(found.into_iter().collect())
    }

    /// The tap distance's findings of `fingers`, each its path, its device
    /// and its run's `Rect`, exactly one, of the devices' `classes`, each
    /// run measured by `measure`.
    #[pyfunction]
    fn tap_distance_findings<'py>(
        py: Python<'py>,
        fingers: Vec<(String, String, Bound<'py, PyAny>)>,
        classes: Vec<((String, String), String)>,
        measure: Bound<'py, PyAny>,
        source: &str,
        guideline: bool,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        use tap_distance::Error;
        let classes: HashMap<(String, String), String> = classes.into_iter().collect();
        let rect_type = py.import("ledare.layout.geometry")?.getattr("Rect")?;
        // Each run's own `Rect`, the first finger's of it, which the
        // measure is given.
        let mut runs: HashMap<geometry::Rect, Bound<'py, PyAny>> = HashMap::new();
        let mut read = Vec::with_capacity(fingers.len());
        for (path, device, diffusion) in fingers {
            if !diffusion.get_type().is(&rect_type) {
                return Err(PyTypeError::new_err(format!(
                    "a finger's diffusion must be a Rect, not {}",
                    diffusion.get_type().name()?
                )));
            }
            let at = |name: &str| -> PyResult<i64> { diffusion.getattr(name)?.extract() };
            let run = geometry::Rect {
                x0: at("x0")?,
                y0: at("y0")?,
                x1: at("x1")?,
                y1: at("y1")?,
            };
            runs.entry(run).or_insert(diffusion);
            read.push(tap_distance::Finger {
                path,
                device,
                diffusion: run,
            });
        }
        let measured = |run: &geometry::Rect, class: &str| -> PyResult<tap_distance::Measured> {
            let (distance, x, y, limit, well_space, within): Measure =
                measure.call1((runs[run].clone(), class))?.extract()?;
            Ok(tap_distance::Measured {
                distance,
                x,
                y,
                limit,
                well_space,
                within,
            })
        };
        let found =
            tap_distance::findings(&read, &classes, measured, source, guideline).map_err(|e| {
                match e {
                    Error::Missing(path, device) => PyKeyError::new_err(((path, device),)),
                    Error::ZeroDivision => PyZeroDivisionError::new_err("float division by zero"),
                    Error::Measure(error) => error,
                }
            })?;
        Ok(findings(py, &found))
    }

    /// The tap contacts' findings of `fingers`, each its path, its device,
    /// its channel and its channel's region, and of the taps' `contacts`,
    /// each with its region, by `hazard`, of every region with `every`.
    #[pyfunction]
    fn tap_contacts_findings<'py>(
        py: Python<'py>,
        fingers: Vec<(String, String, Box4, Option<usize>)>,
        contacts: Vec<(Box4, Option<usize>)>,
        hazard: &[u8],
        every: bool,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let hazard: TapContacts = decoded(hazard, "an answer")?;
        let read: Vec<tap_contacts::Finger> = fingers
            .into_iter()
            .map(|(path, device, channel, region)| tap_contacts::Finger {
                path,
                device,
                channel: rect(channel),
                region,
            })
            .collect();
        let contacts: Vec<(geometry::Rect, Option<usize>)> = contacts
            .into_iter()
            .map(|(r, region)| (rect(r), region))
            .collect();
        let digits = PythonDigits::new(py);
        let found = tap_contacts::findings(&read, &contacts, &hazard, every, &digits);
        digits.raised()?;
        let found = found.map_err(|signoff_items::NotAnInt(part)| not_an_int(py, part))?;
        Ok(findings(py, &found))
    }

    /// A finger as butted_taps.py gives it: its path, its device, its
    /// direction, its channel and its run.
    type ButtedFinger = (String, String, String, Box4, Box4);

    fn butted(fingers: Vec<ButtedFinger>) -> Vec<butted_taps::Finger> {
        fingers
            .into_iter()
            .map(
                |(path, device, direction, channel, diffusion)| butted_taps::Finger {
                    path,
                    device,
                    direction,
                    channel: rect(channel),
                    diffusion: rect(diffusion),
                },
            )
            .collect()
    }

    fn own_taps(taps: Vec<(String, Box4)>) -> Vec<(String, geometry::Rect)> {
        taps.into_iter().map(|(net, r)| (net, rect(r))).collect()
    }

    fn butted_error(e: butted_taps::Error) -> PyErr {
        match e {
            butted_taps::Error::Missing(name) => missing(name),
        }
    }

    /// An end as butted_taps.py reads it: its device, its net, its run, its
    /// side and whether a tap butts it.
    type ButtedEnd = (String, String, Box4, &'static str, bool);

    /// Each outer end of a row of the block's own `fingers`, whose circuit
    /// is `package` and whose cell's own taps are `taps`.
    #[pyfunction]
    fn butted_ends(
        fingers: Vec<ButtedFinger>,
        package: &[u8],
        taps: Vec<(String, Box4)>,
    ) -> PyResult<Vec<ButtedEnd>> {
        let package: Package = decoded(package, "a circuit")?;
        let found =
            butted_taps::ends(&butted(fingers), &package, &own_taps(taps)).map_err(butted_error)?;
        Ok(found
            .into_iter()
            .map(|e| (e.device, e.net, unrect(&e.diffusion), e.side, e.butted))
            .collect())
    }

    /// The rows of `fingers`, each its direction and its fingers' indices.
    #[pyfunction]
    fn butted_rows(fingers: Vec<ButtedFinger>) -> Vec<(&'static str, Vec<usize>)> {
        let read = butted(fingers);
        let all: Vec<&butted_taps::Finger> = read.iter().collect();
        butted_taps::rows(&all)
    }

    /// The butted taps' findings of `fingers` by `hazard`.
    #[pyfunction]
    fn butted_findings<'py>(
        py: Python<'py>,
        fingers: Vec<ButtedFinger>,
        package: &[u8],
        taps: Vec<(String, Box4)>,
        hazard: &[u8],
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let package: Package = decoded(package, "a circuit")?;
        let hazard: ButtedTaps = decoded(hazard, "an answer")?;
        let found = butted_taps::findings(&butted(fingers), &package, &own_taps(taps), &hazard)
            .map_err(butted_error)?;
        Ok(findings(py, &found))
    }

    /// How many devices of the block the butted taps hold.
    #[pyfunction]
    fn butted_held(
        fingers: Vec<ButtedFinger>,
        package: &[u8],
        taps: Vec<(String, Box4)>,
    ) -> PyResult<usize> {
        let package: Package = decoded(package, "a circuit")?;
        butted_taps::held(&butted(fingers), &package, &own_taps(taps)).map_err(butted_error)
    }

    // The routing over resistors (resistor_routing.py).

    /// A finding as resistor_routing.py makes its message of it: its item,
    /// place and words.
    type RoutingRead<'py> = (Bound<'py, PyBytes>, f64, f64, Bound<'py, PyBytes>);

    /// The routing over resistors' findings of `strips`, each its item, its
    /// body and its own nets, against `conductors`, each its layer, its
    /// rectangle and its net, in the order of `layers`: each its item,
    /// place and words, names as Python's "surrogatepass" bytes; an
    /// OverflowError where a strip's covered union passes 128 bits.
    #[pyfunction]
    fn resistor_routing_findings<'py>(
        py: Python<'py>,
        strips: Vec<(Vec<u8>, Box4, Vec<Vec<u8>>)>,
        conductors: Vec<(String, Box4, Vec<u8>)>,
        layers: Vec<String>,
    ) -> PyResult<Vec<RoutingRead<'py>>> {
        let strips: Vec<resistor_routing::Strip> = strips
            .into_iter()
            .map(|(item, body, own)| resistor_routing::Strip {
                item,
                body: rect(body),
                own: own.into_iter().collect(),
            })
            .collect();
        let conductors: Vec<resistor_routing::Conductor> = conductors
            .into_iter()
            .map(|(layer, r, net)| resistor_routing::Conductor {
                layer,
                rect: rect(r),
                net,
            })
            .collect();
        let found = resistor_routing::findings(&strips, &conductors, &layers)
            .map_err(|_| PyOverflowError::new_err("an area past 128 bits"))?;
        Ok(found
            .into_iter()
            .map(|f| {
                (
                    PyBytes::new(py, &f.item),
                    f.x_um,
                    f.y_um,
                    PyBytes::new(py, &f.context),
                )
            })
            .collect())
    }

    // The U-shaped diffusion (u_shaped_diffusion.py).

    /// A finding as u_shaped_diffusion.py makes its message of it: its
    /// item, value and words.
    type UShapedRead<'py> = (Bound<'py, PyBytes>, usize, Bound<'py, PyBytes>);

    /// A U as u_shaped_diffusion.py makes its `U` of it: its floor's start
    /// and end, and its walls.
    type Read = ((i64, i64), (i64, i64), (i128, i128));

    /// Each U of the COMP's rectangles `comp`.
    #[pyfunction]
    fn u_shapes(comp: Vec<Box4>) -> Vec<Read> {
        let comp: Vec<geometry::Rect> = comp.into_iter().map(rect).collect();
        u_shaped_diffusion::us(&comp)
            .into_iter()
            .map(|u| (u.start, u.end, u.walls))
            .collect()
    }

    /// The U-shaped diffusion's findings of the cell's own COMP, `comp`,
    /// each rectangle with its net, and its own fingers' channels, each by
    /// its device, by `hazard`: each its item, value and words, names as
    /// Python's "surrogatepass" bytes.
    #[pyfunction]
    fn u_shaped_findings<'py>(
        py: Python<'py>,
        comp: Vec<(Box4, Vec<u8>)>,
        fingers: Vec<(Vec<u8>, Box4)>,
        hazard: &[u8],
    ) -> PyResult<Vec<UShapedRead<'py>>> {
        let hazard: signoff_rust_proto::ledare::UShapedDiffusion = decoded(hazard, "an answer")?;
        let comp: Vec<(geometry::Rect, Vec<u8>)> =
            comp.into_iter().map(|(r, net)| (rect(r), net)).collect();
        let fingers: Vec<(Vec<u8>, geometry::Rect)> =
            fingers.into_iter().map(|(d, r)| (d, rect(r))).collect();
        Ok(u_shaped_diffusion::findings(&comp, &fingers, &hazard)
            .into_iter()
            .map(|f| {
                (
                    PyBytes::new(py, &f.item),
                    f.value,
                    PyBytes::new(py, &f.context),
                )
            })
            .collect())
    }

    /// How many pieces of the cell's own COMP, `comp`, the check holds.
    #[pyfunction]
    fn u_shaped_held(comp: Vec<Box4>) -> usize {
        let comp: Vec<geometry::Rect> = comp.into_iter().map(rect).collect();
        u_shaped_diffusion::held(&comp)
    }

    // The guard rings (guard_rings.py).

    /// A shape as guard_rings.py gives it: its layer, rectangle and net,
    /// names as Python's "surrogatepass" bytes.
    type RingShape = (Vec<u8>, Box4, Vec<u8>);

    /// A ring as guard_rings.py gives it: its net, whether its taps are a
    /// well's, its sides' taps, top, bottom, left and right, and its rows
    /// of contacts.
    type RingRead = (Vec<u8>, bool, Box4, Box4, Box4, Box4, i128);

    fn ring_of((net, well, top, bottom, left, right, contact_rows): RingRead) -> guard_rings::Ring {
        guard_rings::Ring {
            net,
            well,
            top: rect(top),
            bottom: rect(bottom),
            left: rect(left),
            right: rect(right),
            contact_rows,
        }
    }

    fn tap_rows(rows: Vec<(Box4, i128)>) -> Vec<guard_rings::TapRow> {
        rows.into_iter()
            .map(|(tap, rail_height)| guard_rings::TapRow {
                tap: rect(tap),
                rail_height,
            })
            .collect()
    }

    /// The PDK as guard_rings.py's `_Pdk` answers the crate, `rule` and
    /// `fit`, each rule asked once and its answer, or its error, kept; the
    /// error that it last refused with held for the caller.
    struct RingPdk<'py> {
        pdk: Bound<'py, PyAny>,
        rules: HashMap<String, Result<Vec<i128>, PyErr>>,
        failed: Option<PyErr>,
    }

    impl<'py> RingPdk<'py> {
        fn new(pdk: Bound<'py, PyAny>) -> Self {
            RingPdk {
                pdk,
                rules: HashMap::new(),
                failed: None,
            }
        }

        /// The error that the Python raised where the check refuses: the
        /// PDK's own; a rectangle's, made again by Python's `Rect`, or
        /// grown again, which raise their own; or one past 64 bits.
        fn error(&mut self, refused: guard_rings::Error) -> PyErr {
            ring_error(self.pdk.py(), self.failed.take(), refused)
        }
    }

    impl guard_rings::Pdk for RingPdk<'_> {
        fn rule(&mut self, name: &str) -> Result<Vec<i128>, guard_rings::Error> {
            let py = self.pdk.py();
            let pdk = &self.pdk;
            let got = self.rules.entry(name.to_owned()).or_insert_with(|| {
                pdk.call_method1(intern!(py, "rule"), (name,))
                    .and_then(|v| v.extract::<Vec<i128>>())
            });
            match got {
                Ok(values) => Ok(values.clone()),
                Err(e) => {
                    self.failed = Some(e.clone_ref(py));
                    Err(guard_rings::Error::Raised)
                }
            }
        }

        fn fit(
            &mut self,
            region: &geometry::Rect,
            space: Option<i128>,
        ) -> Result<i128, guard_rings::Error> {
            let py = self.pdk.py();
            match self
                .pdk
                .call_method1(intern!(py, "fit"), (unrect(region), space))
                .and_then(|v| v.extract::<i128>())
            {
                Ok(n) => Ok(n),
                Err(e) => {
                    self.failed = Some(e);
                    Err(guard_rings::Error::Raised)
                }
            }
        }
    }

    fn ring_error(py: Python<'_>, failed: Option<PyErr>, refused: guard_rings::Error) -> PyErr {
        use guard_rings::Error;
        let made = || -> PyResult<Bound<'_, PyAny>> {
            py.import("ledare.layout.geometry")?.getattr("Rect")
        };
        let raised = match refused {
            Error::Raised => {
                return failed.unwrap_or_else(|| PyValueError::new_err("the PDK refused a rule"));
            }
            Error::Made(edges) => {
                made().and_then(|class| class.call1((edges[0], edges[1], edges[2], edges[3])))
            }
            Error::Grown(r, by) => made()
                .and_then(|class| class.call1((r.x0, r.y0, r.x1, r.y1)))
                .and_then(|r| r.call_method1("grown", (by,))),
            Error::PastBits => {
                return PyOverflowError::new_err(
                    "a coordinate past the 64 bits that a Rect or a Transform holds",
                );
            }
        };
        match raised {
            Err(e) => e,
            Ok(_) => PyValueError::new_err("a rectangle that the check refused was made"),
        }
    }

    /// The cell's shapes in a frame of rings, the cell's own or a flattened
    /// subcell's, with its extent and its tap rows, of which guard_rings.py
    /// asks each check of each ring in turn, as the Python checked them.
    #[pyclass(frozen, name = "GuardRingFrame", module = "ledare.signoff._report")]
    struct GuardRingFrame {
        shapes: Vec<guard_rings::Shape>,
        bound: geometry::Rect,
        tap_rows: Vec<guard_rings::TapRow>,
    }

    #[pymethods]
    impl GuardRingFrame {
        /// The frame of `shapes`, the cell's, each its layer, rectangle and
        /// net, within `bound`, with the tap rows `rows`; a subcell's taken
        /// back by the inverse of its placement, `placed`, (x, y, rotation,
        /// mirror).
        #[new]
        #[pyo3(signature = (shapes, bound, rows, placed=None))]
        fn new(
            py: Python<'_>,
            shapes: Vec<RingShape>,
            bound: Box4,
            rows: Vec<(Box4, i128)>,
            placed: Option<(i64, i64, i32, bool)>,
        ) -> PyResult<Self> {
            let shapes: Vec<guard_rings::Shape> = shapes
                .into_iter()
                .map(|(layer, r, net)| guard_rings::Shape {
                    layer,
                    rect: rect(r),
                    net,
                })
                .collect();
            let placed = placed.map(|(x, y, rotation, mirror)| geometry::Transform {
                x,
                y,
                rotation,
                mirror,
            });
            let shapes = guard_rings::frame(shapes, placed).map_err(|e| ring_error(py, None, e))?;
            Ok(GuardRingFrame {
                shapes,
                bound: rect(bound),
                tap_rows: tap_rows(rows),
            })
        }

        /// Each of `ring`'s sides with the contacts that it holds and those
        /// that fit, of `pdk`.
        fn contacts(
            &self,
            ring: RingRead,
            pdk: Bound<'_, PyAny>,
        ) -> PyResult<Vec<(&'static str, i128, i128)>> {
            let mut pdk = RingPdk::new(pdk);
            guard_rings::contacts(&mut pdk, &ring_of(ring), &self.shapes).map_err(|e| pdk.error(e))
        }

        /// Whether `ring`'s m1 on its net is closed around it.
        fn closed(&self, py: Python<'_>, ring: RingRead) -> PyResult<bool> {
            guard_rings::closed(&ring_of(ring), &self.shapes).map_err(|e| ring_error(py, None, e))
        }

        /// Each of `ring`'s sides with room beside its metal, of `pdk`.
        fn widths(
            &self,
            ring: RingRead,
            pdk: Bound<'_, PyAny>,
        ) -> PyResult<Vec<(&'static str, String)>> {
            let mut pdk = RingPdk::new(pdk);
            guard_rings::widths(
                &mut pdk,
                &ring_of(ring),
                &self.shapes,
                &self.bound,
                &self.tap_rows,
            )
            .map_err(|e| pdk.error(e))
        }

        /// Each of `ring`'s sides with room beside it for another row of
        /// contacts, of `pdk`.
        fn rooms(
            &self,
            ring: RingRead,
            pdk: Bound<'_, PyAny>,
        ) -> PyResult<Vec<(&'static str, &'static str)>> {
            let mut pdk = RingPdk::new(pdk);
            guard_rings::rooms(&mut pdk, &ring_of(ring), &self.shapes, &self.bound)
                .map_err(|e| pdk.error(e))
        }
    }

    /// A ring side's metal, its bands along `tap`, of the ring's net's m1,
    /// `own`, but along it `outside`; None where a stretch has none.
    #[pyfunction]
    fn guard_ring_metal(
        tap: Box4,
        horizontal: bool,
        own: Vec<Box4>,
        outside: Vec<(i128, i128)>,
    ) -> Option<Vec<Box4>> {
        let own: Vec<geometry::Rect> = own.into_iter().map(rect).collect();
        guard_rings::metal(&rect(tap), horizontal, &own, &outside)
            .map(|bands| bands.iter().map(unrect).collect())
    }

    // The contact coverage (contact_coverage.py).

    /// A measure as contact_coverage.py ranks it: its item, and its widest
    /// run's length, squares, x and y.
    type CoverageRead<'py> = (Bound<'py, PyBytes>, f64, f64, f64, f64);

    /// Each item of a layer, of `items`, each with its shapes, in their
    /// order, that has a run, with its widest, of the layer's `cuts` and,
    /// of the sources and drains, its `channels`, in squares where
    /// `by_squares`.
    #[pyfunction]
    fn contact_coverage_measured<'py>(
        py: Python<'py>,
        items: Vec<(Vec<u8>, Vec<Box4>)>,
        cuts: Vec<Box4>,
        channels: Option<Vec<Box4>>,
        by_squares: bool,
    ) -> Vec<CoverageRead<'py>> {
        let rects =
            |given: Vec<Box4>| -> Vec<geometry::Rect> { given.into_iter().map(rect).collect() };
        let layer = contact_coverage::Layer {
            items: items
                .into_iter()
                .map(|(item, r)| (item, rects(r)))
                .collect(),
            cuts: rects(cuts),
            channels: channels.map(rects),
            by_squares,
        };
        contact_coverage::measured(&layer)
            .into_iter()
            .map(|(item, run, _)| {
                (
                    PyBytes::new(py, &item),
                    run.length,
                    run.squares,
                    run.x,
                    run.y,
                )
            })
            .collect()
    }

    /// Each run of `shapes` that no cut of `cuts` reaches, along each
    /// shape's axis, `along_y`, in squares where `by_squares`: its length,
    /// squares, x and y.
    #[pyfunction]
    fn contact_coverage_runs(
        shapes: Vec<Box4>,
        cuts: Vec<Box4>,
        along_y: Vec<bool>,
        by_squares: bool,
    ) -> Vec<(f64, f64, f64, f64)> {
        let shapes: Vec<geometry::Rect> = shapes.into_iter().map(rect).collect();
        let cuts: Vec<geometry::Rect> = cuts.into_iter().map(rect).collect();
        contact_coverage::runs(&shapes, &cuts, &along_y, by_squares)
            .into_iter()
            .map(|r| (r.length, r.squares, r.x, r.y))
            .collect()
    }

    // The source's taps (source_taps.py).

    fn rects(given: Vec<Box4>) -> Vec<geometry::Rect> {
        given.into_iter().map(rect).collect()
    }

    /// The taps of `taps`, by their places, under `pplus` and in no `nwell`,
    /// or under `nplus` and in an `nwell`.
    #[pyfunction]
    fn source_taps_taps(
        taps: Vec<Box4>,
        pplus: Vec<Box4>,
        nplus: Vec<Box4>,
        nwell: Vec<Box4>,
    ) -> Vec<usize> {
        source_taps::taps_of(&rects(taps), &rects(pplus), &rects(nplus), &rects(nwell))
    }

    /// Of each query, a region and its group of taps, the nearest's place
    /// in the group.
    #[pyfunction]
    fn source_taps_nearest(
        queries: Vec<(Box4, usize)>,
        groups: Vec<Vec<Box4>>,
    ) -> PyResult<Vec<usize>> {
        let groups: Vec<Vec<geometry::Rect>> = groups.into_iter().map(rects).collect();
        if queries.iter().any(|q| q.1 >= groups.len()) {
            return Err(PyValueError::new_err(
                "a query's group isn't among the groups",
            ));
        }
        let queries: Vec<(geometry::Rect, usize)> =
            queries.into_iter().map(|(r, g)| (rect(r), g)).collect();
        Ok(source_taps::nearest(&queries, &groups))
    }

    /// Each finger's source's region's edges, of one row's `fingers`, each
    /// its channel, its run, whether its gate runs along y and whether its
    /// source is on its low side.
    #[pyfunction]
    fn source_taps_regions(fingers: Vec<(Box4, Box4, bool, bool)>) -> Vec<[i64; 4]> {
        let fingers: Vec<source_taps::Finger> = fingers
            .into_iter()
            .map(|(c, r, along_y, low)| (rect(c), rect(r), along_y, low))
            .collect();
        source_taps::source_edges(&fingers)
    }

    /// Of `channels`, those that each of `actives` holds, by their places,
    /// and those that none holds.
    #[pyfunction]
    fn source_taps_partitioned(
        actives: Vec<Box4>,
        channels: Vec<Box4>,
    ) -> (Vec<Vec<usize>>, Vec<usize>) {
        source_taps::partitioned(&rects(actives), &rects(channels))
    }

    /// What a part of the drawing drew, its own shapes by layer, to hold a
    /// row or a tap drawn again to it.
    #[pyclass(frozen, name = "SourceTapsDrawing", module = "ledare.signoff._report")]
    struct SourceTapsDrawing {
        drawing: source_taps::Drawing,
    }

    /// A way that a row or a tap drawn again isn't the cell's: its layer,
    /// and of a shape not all drawn, its rectangle.
    type WrongRead<'py> = (Bound<'py, PyBytes>, Option<Box4>);

    #[pymethods]
    impl SourceTapsDrawing {
        #[new]
        fn new(drawn: Vec<(Vec<u8>, Vec<Box4>)>) -> Self {
            SourceTapsDrawing {
                drawing: source_taps::Drawing::new(
                    drawn
                        .into_iter()
                        .map(|(layer, r)| (layer, rects(r)))
                        .collect(),
                ),
            }
        }

        /// Each way that `shapes`, each its layer and rectangle, aren't the
        /// drawing's, of the layers `exact` held exactly.
        fn held<'py>(
            &self,
            py: Python<'py>,
            shapes: Vec<(Vec<u8>, Box4)>,
            exact: Vec<Vec<u8>>,
        ) -> Vec<WrongRead<'py>> {
            let shapes: Vec<(Vec<u8>, geometry::Rect)> =
                shapes.into_iter().map(|(l, r)| (l, rect(r))).collect();
            self.drawing
                .held(&shapes, &exact)
                .into_iter()
                .map(|w| match w {
                    source_taps::Wrong::Exact(layer) => (PyBytes::new(py, &layer), None),
                    source_taps::Wrong::Undrawn(layer, r) => {
                        (PyBytes::new(py, &layer), Some(unrect(&r)))
                    }
                })
                .collect()
        }
    }

    // The matched cuts (matched_cuts.py).

    /// A shape that a device's cuts land on, as matched_cuts.py gives it:
    /// its layer, place and net.
    type LandRead = (Vec<u8>, Box4, Vec<u8>);

    /// A cut layer as matched_cuts.py gives it: its name, the layers below
    /// and the one above.
    type CutLayerRead = (Vec<u8>, Vec<Vec<u8>>, Vec<u8>);

    /// A matched resistor to find the strips of: its cell's place, its
    /// body and head layers, and its nets.
    type StripQuery = (usize, Vec<u8>, Vec<u8>, Vec<Vec<u8>>);

    /// The cell's shapes by layer, as matched_cuts.py gives them.
    type LayersRead = Vec<(Vec<u8>, Vec<(Box4, Vec<u8>)>)>;

    fn matched_layers(given: LayersRead) -> matched_cuts::Layers {
        matched_cuts::Layers {
            by_layer: given
                .into_iter()
                .map(|(layer, shapes)| {
                    (
                        layer,
                        shapes.into_iter().map(|(r, net)| (rect(r), net)).collect(),
                    )
                })
                .collect(),
        }
    }

    fn lands(given: Vec<LandRead>) -> Vec<matched_cuts::Land> {
        given
            .into_iter()
            .map(|(layer, r, net)| (layer, rect(r), net))
            .collect()
    }

    /// A cut as matched_cuts.py makes its `Cut` of it: its layer, place,
    /// net and owners, by their places among the devices, as native
    /// unsigned ints of 32 bits, packed, which a `memoryview` reads, so that
    /// a cut of many owners crosses as their bytes, not an int each.
    type MatchedCutRead<'py> = (
        Bound<'py, PyBytes>,
        Box4,
        Bound<'py, PyBytes>,
        Bound<'py, PyBytes>,
    );

    /// The cuts of the matched fingers, of their `channels`, and of the
    /// matched resistors, of their heads, `resistors`, among `layers`, by
    /// the cut layers `cut_layers`, each its name, the layers below and the
    /// one above, the `straps` and their `top`.
    #[pyfunction]
    #[allow(clippy::too_many_arguments)]
    fn matched_cuts_cuts<'py>(
        py: Python<'py>,
        channels: Vec<Box4>,
        resistors: Vec<Vec<LandRead>>,
        devices: Vec<usize>,
        layers: LayersRead,
        cut_layers: Vec<CutLayerRead>,
        straps: Vec<Vec<u8>>,
        top: Vec<u8>,
    ) -> PyResult<Vec<MatchedCutRead<'py>>> {
        let channels: Vec<geometry::Rect> = channels.into_iter().map(rect).collect();
        let resistors: Vec<Vec<matched_cuts::Land>> = resistors.into_iter().map(lands).collect();
        let cut_layers: Vec<matched_cuts::CutLayer> = cut_layers
            .into_iter()
            .map(|(name, below, above)| matched_cuts::CutLayer { name, below, above })
            .collect();
        if devices.len() != channels.len() + resistors.len() {
            return Err(PyValueError::new_err("a device for each land"));
        }
        Ok(matched_cuts::cuts(
            &channels,
            &resistors,
            &devices,
            &matched_layers(layers),
            &cut_layers,
            &straps,
            &top,
        )
        .into_iter()
        .map(|c| {
            (
                PyBytes::new(py, &c.layer),
                unrect(&c.rect),
                PyBytes::new(py, &c.net),
                PyBytes::new(
                    py,
                    &c.owners
                        .iter()
                        .flat_map(|&o| {
                            u32::try_from(o)
                                .expect("fewer devices than 2^32")
                                .to_ne_bytes()
                        })
                        .collect::<Vec<u8>>(),
                ),
            )
        })
        .collect())
    }

    /// Of each query, a matched resistor's cell, by its place among
    /// `drawn`, its body and head layers and its nets: its strips, how
    /// many, and their heads, by their places among the cell's shapes.
    #[pyfunction]
    fn matched_cuts_strips(
        drawn: Vec<Vec<LandRead>>,
        queries: Vec<StripQuery>,
    ) -> PyResult<Vec<(usize, Vec<usize>)>> {
        let drawn: Vec<Vec<matched_cuts::Land>> = drawn.into_iter().map(lands).collect();
        if queries.iter().any(|q| q.0 >= drawn.len()) {
            return Err(PyValueError::new_err(
                "a query's cell isn't among the cells",
            ));
        }
        Ok(matched_cuts::strips(&drawn, &queries))
    }

    /// How far `shapes` enclose `cut` on every side; -1 where they don't
    /// cover it.
    #[pyfunction]
    fn matched_cuts_enclosure(cut: Box4, shapes: Vec<Box4>) -> i64 {
        let shapes: Vec<geometry::Rect> = shapes.into_iter().map(rect).collect();
        matched_cuts::enclosure(&rect(cut), &shapes)
    }

    /// The cell's shapes by layer, as matched_cuts.py gives them, to ask
    /// how a conductor encloses a cut, a judgement at a time.
    #[pyclass(name = "MatchedCutsLayers", module = "ledare.signoff._report")]
    struct MatchedCutsLayers {
        asked: matched_cuts::Enclosures,
    }

    #[pymethods]
    impl MatchedCutsLayers {
        #[new]
        fn new(layers: LayersRead) -> Self {
            MatchedCutsLayers {
                asked: matched_cuts::Enclosures::new(matched_layers(layers)),
            }
        }

        /// How `layer`'s shapes of `net` near `cut` enclose it: those that
        /// touch its reach where `touching`, else those that overlap it.
        fn enclosure(
            &mut self,
            cut: Box4,
            net: Vec<u8>,
            layer: Vec<u8>,
            touching: bool,
        ) -> PyResult<i64> {
            self.asked
                .enclosure(&rect(cut), &net, &layer, touching)
                .ok_or_else(|| {
                    PyOverflowError::new_err(
                        "a coordinate past the 64 bits that a Rect or a Transform holds",
                    )
                })
        }
    }

    // The redundant cuts (redundant_cuts.py).

    /// A name as Python's text as "surrogatepass" writes it.
    type Text = Vec<u8>;

    /// A cut as redundant_cuts.py gives it: its path, its drawing's scope,
    /// its rectangle, its net as its cell names it and as the top cell does.
    type CutRead = (Text, Text, Box4, Text, Text);

    /// A held cut layer as redundant_cuts.py gives it: its name, the
    /// layers below and above, its cuts, and the conductors below, by
    /// layer, and above, each with its net.
    type LayerRead = (
        String,
        Vec<String>,
        String,
        Vec<CutRead>,
        Vec<(String, Vec<(Box4, Text)>)>,
        Vec<(Box4, Text)>,
    );

    /// What the cells state: by path and scope, the nets kept single and
    /// their reasons; and the vias' cuts, by path, scope, layer and
    /// rectangle, with the via and the reason.
    type StatementsRead = (
        Vec<((Text, Text), Vec<(Text, Text)>)>,
        Vec<((Text, Text, Text, Box4), (Text, Text))>,
    );

    fn cut_layers(given: Vec<LayerRead>) -> Vec<redundant_cuts::Layer> {
        let nets = |shapes: Vec<(Box4, Text)>| -> Vec<(geometry::Rect, Text)> {
            shapes.into_iter().map(|(r, n)| (rect(r), n)).collect()
        };
        given
            .into_iter()
            .map(
                |(name, below, above, cuts, lows, highs)| redundant_cuts::Layer {
                    name,
                    below,
                    above,
                    cuts: cuts
                        .into_iter()
                        .map(|(path, scope, r, net, named)| redundant_cuts::Cut {
                            path,
                            scope,
                            rect: rect(r),
                            net,
                            named,
                        })
                        .collect(),
                    lows: lows
                        .into_iter()
                        .map(|(layer, s)| (layer, nets(s)))
                        .collect(),
                    highs: nets(highs),
                },
            )
            .collect()
    }

    fn statements((stated, named): StatementsRead) -> redundant_cuts::Statements {
        redundant_cuts::Statements {
            stated: stated
                .into_iter()
                .map(|(key, nets)| (key, nets.into_iter().collect()))
                .collect(),
            named: named
                .into_iter()
                .map(|((path, scope, layer, r), said)| ((path, scope, layer, rect(r)), said))
                .collect(),
        }
    }

    /// A finding as redundant_cuts.py makes its message of it: its item,
    /// place and words.
    type FindingRead<'py> = (Bound<'py, PyBytes>, f64, f64, String);

    /// A stated shortfall as redundant_cuts.py makes its message of it:
    /// its item, how many cuts, the reason and the vias.
    type StatedRead<'py> = (
        Bound<'py, PyBytes>,
        usize,
        Bound<'py, PyBytes>,
        Vec<Bound<'py, PyBytes>>,
    );

    /// The redundant cuts' findings of `layers`, whose cells state
    /// `stated`, and the stated single cuts, names as Python's
    /// "surrogatepass" bytes.
    #[pyfunction]
    fn redundant_cuts_findings<'py>(
        py: Python<'py>,
        layers: Vec<LayerRead>,
        stated: StatementsRead,
    ) -> (Vec<FindingRead<'py>>, Vec<StatedRead<'py>>) {
        let (found, answers) = redundant_cuts::findings(&cut_layers(layers), &statements(stated));
        let found = found
            .into_iter()
            .map(|f| (PyBytes::new(py, &f.item), f.x_um, f.y_um, f.context))
            .collect();
        let answers = answers
            .into_iter()
            .map(|a| {
                (
                    PyBytes::new(py, &a.item),
                    a.cuts,
                    PyBytes::new(py, &a.why),
                    a.at.iter().map(|v| PyBytes::new(py, v)).collect(),
                )
            })
            .collect();
        (found, answers)
    }

    /// A connection by one cut as redundant_cuts.py makes its `Single` of
    /// it: its cut, layer, net, reason and via.
    type SingleRead<'py> = (
        Box4,
        String,
        Bound<'py, PyBytes>,
        Bound<'py, PyBytes>,
        Bound<'py, PyBytes>,
    );

    /// Each connection by one cut of `layers`, whose cells state `stated`.
    #[pyfunction]
    fn redundant_singles<'py>(
        py: Python<'py>,
        layers: Vec<LayerRead>,
        stated: StatementsRead,
    ) -> Vec<SingleRead<'py>> {
        redundant_cuts::singles(&cut_layers(layers), &statements(stated))
            .into_iter()
            .map(|s| {
                (
                    unrect(&s.cut),
                    s.layer,
                    PyBytes::new(py, &s.net),
                    PyBytes::new(py, &s.why),
                    PyBytes::new(py, &s.via),
                )
            })
            .collect()
    }

    /// The records of the cells of `library`, a `Library`'s bytes, on the
    /// rules of `descriptor`, a `Pdk`'s, as a `SignoffReport`'s bytes that
    /// hold them alone (`signoff_records::read`): a coordinate past 64 bits
    /// an OverflowError, a missing rule `error`, tech.py's TechError, in the
    /// rules' words, and the rules' others as tech.py raised them.
    #[pyfunction]
    fn signoff_records<'py>(
        py: Python<'py>,
        library: Vec<u8>,
        descriptor: &[u8],
        error: &Bound<'py, PyType>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        use ::signoff_records::Failure;
        let found = py.detach(|| ::signoff_records::read(library, descriptor));
        match found {
            Ok(report) => Ok(PyBytes::new(py, &report.encode_to_vec())),
            Err(Failure::Overflow) => Err(PyOverflowError::new_err(
                "a coordinate past the 64 bits that a Rect or a Transform holds",
            )),
            Err(Failure::Empty(empty)) => Err(PyValueError::new_err(empty.to_string())),
            Err(Failure::Unread(words)) => Err(PyValueError::new_err(words)),
            Err(Failure::Tech(failure)) => Err(rules_error(error, failure)),
        }
    }

    /// One of the rules' errors as tech.py raised it: a missing rule
    /// `error`, the caller's TechError, in the rules' words; the others
    /// Python's own.
    fn rules_error(error: &Bound<'_, PyType>, failure: tech::Error) -> PyErr {
        match failure {
            tech::Error::Rules(words) => PyErr::from_type(error.clone(), words),
            tech::Error::NoGrid => PyZeroDivisionError::new_err(failure.to_string()),
            tech::Error::Overflow => PyOverflowError::new_err(failure.to_string()),
            tech::Error::NoStep => PyIndexError::new_err(failure.to_string()),
        }
    }

    /// `value` as bytes, where it is exactly Python's `bytes`; a TypeError
    /// naming `what` and its type otherwise, before anything is read of it.
    fn exact_bytes<'a, 'py>(value: &'a Bound<'py, PyAny>, what: &str) -> PyResult<&'a [u8]> {
        if !value.is_exact_instance_of::<PyBytes>() {
            return Err(PyTypeError::new_err(format!(
                "{what} must be bytes, not {}",
                value.get_type().name()?
            )));
        }
        Ok(value.cast::<PyBytes>()?.as_bytes())
    }

    /// `value` as a bool, where it is exactly Python's `bool`; a TypeError
    /// otherwise.
    fn exact_bool(value: &Bound<'_, PyAny>) -> PyResult<bool> {
        if !value.is_exact_instance_of::<pyo3::types::PyBool>() {
            return Err(PyTypeError::new_err(format!(
                "every must be a bool, not {}",
                value.get_type().name()?
            )));
        }
        value.is_truthy()
    }

    /// The cells of a layout, read once of their message, which the taps'
    /// checks read (`signoff_cells::Cells`): `library`, `circuit` and
    /// `descriptor` exactly bytes, a `Library`'s, a `Package`'s and a
    /// `Pdk`'s, and `error` the class that a missing rule raises, tech.py's
    /// TechError, which crosses as the class: each method raises it with the
    /// rules' words, as tech.py's `_core.Tech` does. Each check's findings
    /// cross back as `SignoffFinding`s' bytes; fingers that aren't the
    /// circuit's are fingers.py's FingerError, of the top's name and every
    /// problem.
    ///
    /// Frozen, and shared across threads: no method holds a borrow of it
    /// while it calls Python, as a frozen class has none to hold, and a
    /// worker's failed check, whose traceback holds the cells, may release
    /// them on another thread (`cells_binding_test`).
    #[pyclass(frozen, name = "Cells", module = "ledare.signoff._report")]
    struct PyCells {
        cells: ::signoff_cells::Cells,
        error: Py<PyType>,
    }

    /// A failure of the cells' checks as the Python raised it, a missing
    /// rule `error`.
    fn cells_error(
        py: Python<'_>,
        error: &Bound<'_, PyType>,
        failure: ::signoff_cells::Failure,
    ) -> PyErr {
        use ::signoff_cells::Failure;
        match failure {
            Failure::Overflow => PyOverflowError::new_err(
                "a coordinate past the 64 bits that a Rect or a Transform holds",
            ),
            Failure::Unread(words) => PyValueError::new_err(words),
            Failure::Tech(failure) => rules_error(error, failure),
            Failure::Empty(empty) => PyValueError::new_err(empty.to_string()),
            Failure::Fingers(found) => {
                let raised = py
                    .import("ledare.layout.fingers")
                    .and_then(|m| m.getattr("FingerError"))
                    .and_then(|class| class.call1((found.cell, found.problems)));
                match raised {
                    Ok(error) => PyErr::from_value(error),
                    Err(error) => error,
                }
            }
            Failure::Cycle => recursion(),
            Failure::Missing(path, device) => PyKeyError::new_err(((path, device),)),
            Failure::NoModule(name) => missing(name),
            Failure::ZeroDivision => PyZeroDivisionError::new_err("float division by zero"),
            Failure::NotAnInt(signoff_items::NotAnInt(part)) => not_an_int(py, part),
            Failure::Strips(found) => raised_of(
                py,
                "ledare.signoff.matched_cuts.matched_cuts",
                "StripError",
                (found.cell, found.problems),
            ),
            Failure::Units(found) => {
                let problems: Vec<String> = found
                    .problems
                    .iter()
                    .map(|p| String::from_utf8_lossy(p).into_owned())
                    .collect();
                raised_of(
                    py,
                    "ledare.signoff.passive_units",
                    "UnitError",
                    (found.cell, problems),
                )
            }
            Failure::Area => PyOverflowError::new_err("an area past 128 bits"),
            Failure::Key(key) => PyKeyError::new_err(key),
            Failure::Drawn(failure) => drawn_error(error, failure),
            Failure::Rings(refused) => ring_error(py, None, refused),
            Failure::Bias(refused) => match refused {
                well_bias::Error::Bias(words) => raised_with(
                    py,
                    "ledare.signoff.well_bias.well_bias",
                    "WellBiasError",
                    words,
                ),
                well_bias::Error::Missing(name) => missing(name),
                well_bias::Error::Role(words) => PyValueError::new_err(words),
                well_bias::Error::Recursion => recursion(),
            },
            Failure::CellEmpty(name) => raised_with(
                py,
                "ledare.layout.cell",
                "CellError",
                format!("{name} is empty"),
            ),
            Failure::Rebuild(words) => raised_with(
                py,
                "ledare.signoff.source_taps.source_taps",
                "RebuildError",
                words,
            ),
            Failure::Rows(failure) => rows_error(py, error, failure),
            Failure::Assertion(words) => PyAssertionError::new_err(words),
            Failure::Value(words) => PyValueError::new_err(words),
            Failure::Edge(words) => PyOverflowError::new_err(words),
            Failure::KeyRect(r) => {
                let made = py
                    .import("ledare.layout.geometry")
                    .and_then(|m| m.getattr("Rect"))
                    .and_then(|class| class.call1((r.x0, r.y0, r.x1, r.y1)));
                match made {
                    Ok(rect) => PyKeyError::new_err(rect.unbind()),
                    Err(error) => error,
                }
            }
        }
    }

    /// A row's drawing's error as the rows' binding raised it
    /// (placement_extension.rs's `Rules::fail`): a rule's as the rules raise
    /// it, a missing one `error`; a row that can't be drawn mos.py's
    /// MosError; rows beyond their taps placed.py's RowsError; and Python's
    /// own.
    fn rows_error(py: Python<'_>, error: &Bound<'_, PyType>, failure: rows::Error) -> PyErr {
        match failure {
            rows::Error::Devices(devices::Error::Mos(words)) => {
                raised_with(py, "ledare.layout.devices.mos", "MosError", words)
            }
            rows::Error::Devices(failure) => drawn_error(error, failure),
            rows::Error::Rows(words) => {
                raised_with(py, "ledare.layout.rows.placed", "RowsError", words)
            }
            rows::Error::Assertion(words) => PyAssertionError::new_err(words),
            rows::Error::Overflow(words) => PyOverflowError::new_err(words),
        }
    }

    /// A drawing's error as the layout's extension raised it of no class of
    /// its own (core_extension.rs's `drawn`): a rule's as the rules raise
    /// it, a missing one `error`; a row's or passives' a ValueError.
    fn drawn_error(error: &Bound<'_, PyType>, failure: devices::Error) -> PyErr {
        match failure {
            devices::Error::Tech(failure) => rules_error(error, failure),
            devices::Error::Mos(words) | devices::Error::Passives(words) => {
                PyValueError::new_err(words)
            }
            devices::Error::Key(key) => PyKeyError::new_err(key),
            devices::Error::KeyInt(key) => PyKeyError::new_err(key),
            devices::Error::Index(words) => PyIndexError::new_err(words),
            failure @ (devices::Error::Empty(_) | devices::Error::Value(_)) => {
                PyValueError::new_err(failure.to_string())
            }
        }
    }

    /// The error that the class `name` of `module` makes of `words`, or the
    /// error of making it.
    fn raised_with(py: Python<'_>, module: &str, name: &str, words: String) -> PyErr {
        let made = py
            .import(module)
            .and_then(|m| m.getattr(name))
            .and_then(|class| class.call1((words,)));
        match made {
            Ok(error) => PyErr::from_value(error),
            Err(error) => error,
        }
    }

    /// The error that the class `name` of `module` makes of `args`, or the
    /// error of making it.
    fn raised_of(py: Python<'_>, module: &str, name: &str, args: (String, Vec<String>)) -> PyErr {
        let made = py
            .import(module)
            .and_then(|m| m.getattr(name))
            .and_then(|class| class.call1(args));
        match made {
            Ok(error) => PyErr::from_value(error),
            Err(error) => error,
        }
    }

    impl PyCells {
        fn failed(&self, py: Python<'_>, failure: ::signoff_cells::Failure) -> PyErr {
            cells_error(py, self.error.bind(py), failure)
        }
    }

    #[pymethods]
    impl PyCells {
        #[new]
        fn new(
            library: &Bound<'_, PyAny>,
            circuit: &Bound<'_, PyAny>,
            descriptor: &Bound<'_, PyAny>,
            error: &Bound<'_, PyAny>,
        ) -> PyResult<Self> {
            let py = library.py();
            let library = exact_bytes(library, "library")?.to_vec();
            let circuit = exact_bytes(circuit, "circuit")?.to_vec();
            let descriptor = exact_bytes(descriptor, "descriptor")?;
            let error = match error.cast::<PyType>() {
                Ok(class) if class.is_subclass_of::<pyo3::exceptions::PyException>()? => {
                    class.clone().unbind()
                }
                _ => {
                    return Err(PyTypeError::new_err(format!(
                        "error must be an exception's class, not {}",
                        error.get_type().name()?
                    )));
                }
            };
            match ::signoff_cells::Cells::read(library, circuit, descriptor) {
                Ok(cells) => Ok(PyCells { cells, error }),
                Err(failure) => Err(cells_error(py, error.bind(py), failure)),
            }
        }

        /// The cell's MOSFET fingers, as fingers.py's `fingers` gives them,
        /// its `Finger`s, with their `Rect`s and `Edge`s, found once of the
        /// cells, which the checks here read too; fingers.py's FingerError
        /// where they aren't the circuit's.
        fn fingers<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
            use ::signoff_cells::{direction_word, side_word, within_word};
            let found = self.cells.fingers().map_err(|f| self.failed(py, f))?;
            let module = py.import("ledare.layout.fingers")?;
            let (finger, edge) = (module.getattr("Finger")?, module.getattr("Edge")?);
            let rect_type = py.import("ledare.layout.geometry")?.getattr("Rect")?;
            let rect = |r: geometry::Rect| rect_type.call1((r.x0, r.y0, r.x1, r.y1));
            found
                .iter()
                .map(|f| {
                    let wells = f
                        .wells
                        .iter()
                        .map(|e| edge.call1((e.x0, e.y0, e.x1, e.y1)))
                        .collect::<PyResult<Vec<_>>>()?;
                    let fields = pyo3::types::PyDict::new(py);
                    fields.set_item("path", &f.path)?;
                    fields.set_item("module", &f.module)?;
                    fields.set_item("device", &f.device)?;
                    fields.set_item("channel", rect(f.channel)?)?;
                    fields.set_item("direction", direction_word(f.direction))?;
                    fields.set_item("source", f.source.map(side_word))?;
                    fields.set_item("diffusion", rect(f.diffusion)?)?;
                    fields.set_item("source_diffusion", f.source_diffusion)?;
                    fields.set_item("drain_diffusion", f.drain_diffusion)?;
                    fields.set_item("well", within_word(f.well))?;
                    fields.set_item("region", f.region)?;
                    fields.set_item("wells", pyo3::types::PyTuple::new(py, wells)?)?;
                    fields.set_item("dummy", f.dummy)?;
                    finger.call((), Some(&fields))
                })
                .collect()
        }

        /// Finds the cell's fingers, once, as `fingers` does, without
        /// making their Python objects: fingers.py's FingerError where they
        /// aren't the circuit's.
        fn find_fingers(&self, py: Python<'_>) -> PyResult<()> {
            self.cells
                .fingers()
                .map(|_| ())
                .map_err(|f| self.failed(py, f))
        }

        /// The tap distance's findings, by the descriptor's own answer
        /// (tap_distance.py's `findings`).
        fn tap_distance<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyBytes>>> {
            let found = self.cells.tap_distance().map_err(|f| self.failed(py, f))?;
            Ok(findings(py, &found))
        }

        /// The tap contacts' findings by `hazard`, exactly a `TapContacts`'
        /// bytes, of every region where `every`, exactly a bool
        /// (tap_contacts.py's `findings`).
        fn tap_contacts<'py>(
            &self,
            py: Python<'py>,
            hazard: &Bound<'py, PyAny>,
            every: &Bound<'py, PyAny>,
        ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
            let hazard: TapContacts = decoded(exact_bytes(hazard, "hazard")?, "an answer")?;
            let every = exact_bool(every)?;
            let digits = PythonDigits::new(py);
            let found = self.cells.tap_contacts(&hazard, every, &digits);
            digits.raised()?;
            let found = found.map_err(|f| self.failed(py, f))?;
            Ok(findings(py, &found))
        }

        /// The butted taps' findings by `hazard`, exactly a `ButtedTaps`'
        /// bytes (butted_taps.py's `findings`).
        fn butted_taps<'py>(
            &self,
            py: Python<'py>,
            hazard: &Bound<'py, PyAny>,
        ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
            let hazard: ButtedTaps = decoded(exact_bytes(hazard, "hazard")?, "an answer")?;
            let found = self
                .cells
                .butted_taps(&hazard)
                .map_err(|f| self.failed(py, f))?;
            Ok(findings(py, &found))
        }

        /// The contact coverage's findings by `hazard`, exactly a
        /// `ContactCoverage`'s bytes, of every item where `every`, exactly a
        /// bool (contact_coverage.py's `findings`): the bytes of a
        /// `SignoffReport` that holds them alone, which a caller merges into
        /// its own, so that many findings cross as one message.
        fn contact_coverage<'py>(
            &self,
            py: Python<'py>,
            hazard: &Bound<'py, PyAny>,
            every: &Bound<'py, PyAny>,
        ) -> PyResult<Bound<'py, PyBytes>> {
            let hazard: signoff_rust_proto::ledare::ContactCoverage =
                decoded(exact_bytes(hazard, "hazard")?, "an answer")?;
            let every = exact_bool(every)?;
            let findings = self
                .cells
                .contact_coverage(&hazard, every)
                .map_err(|f| self.failed(py, f))?;
            let report = report_rust_proto::ledare::SignoffReport {
                findings,
                ..Default::default()
            };
            Ok(PyBytes::new(py, &report.encode_to_vec()))
        }

        /// The redundant cuts' findings by `hazard`, exactly a
        /// `RedundantCuts`' bytes, and the stated single cuts
        /// (redundant_cuts.py's `findings`): the bytes of a `SignoffReport`
        /// that holds them alone, the findings in its `findings` and the
        /// stated in its `stated`, which a caller merges into its own.
        fn redundant_cuts<'py>(
            &self,
            py: Python<'py>,
            hazard: &Bound<'py, PyAny>,
        ) -> PyResult<Bound<'py, PyBytes>> {
            let hazard: signoff_rust_proto::ledare::RedundantCuts =
                decoded(exact_bytes(hazard, "hazard")?, "an answer")?;
            let report = self
                .cells
                .redundant_cuts_report(&hazard)
                .map_err(|f| self.failed(py, f))?;
            Ok(PyBytes::new(py, &report))
        }

        /// The cuts of the matched transistors and resistors, found once
        /// (matched_cuts.py's `cuts`): matched_cuts.py's StripError where a
        /// matched resistor's strip isn't found.
        fn matched_cuts(&self, py: Python<'_>) -> PyResult<()> {
            let digits = PythonDigits::new(py);
            let found = self.cells.matched_cuts(&digits).map(|_| ());
            digits.raised()?;
            found.map_err(|f| self.failed(py, f))
        }

        /// The matched cuts' judgements for the deck's comparison by
        /// `hazard`, exactly a `MatchedCuts`' bytes, under `guidelines`, each
        /// a cut's layer, a conductor and the guideline that the deck holds
        /// them by, as `MatchedCutJudgement`s' bytes (matched_cuts.py's
        /// `judgements`).
        fn matched_judgements<'py>(
            &self,
            py: Python<'py>,
            hazard: &Bound<'py, PyAny>,
            guidelines: Vec<(String, String, String)>,
        ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
            let hazard: pdk_rust_proto::ledare::MatchedCuts =
                decoded(exact_bytes(hazard, "hazard")?, "an answer")?;
            let digits = PythonDigits::new(py);
            let found = self.cells.matched_judgements(&hazard, &guidelines, &digits);
            digits.raised()?;
            let found = found.map_err(|f| self.failed(py, f))?;
            Ok(found
                .iter()
                .map(|j| PyBytes::new(py, &j.encode_to_vec()))
                .collect())
        }

        /// The matched cuts' findings by `hazard`, exactly a `MatchedCuts`'
        /// bytes (matched_cuts.py's `findings`).
        fn matched_findings<'py>(
            &self,
            py: Python<'py>,
            hazard: &Bound<'py, PyAny>,
        ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
            let hazard: pdk_rust_proto::ledare::MatchedCuts =
                decoded(exact_bytes(hazard, "hazard")?, "an answer")?;
            let digits = PythonDigits::new(py);
            let found = self.cells.matched_findings(&hazard, &digits);
            digits.raised()?;
            let found = found.map_err(|f| self.failed(py, f))?;
            Ok(findings(py, &found))
        }

        /// The block's stated answers of the matched cuts by `hazard`,
        /// exactly a `MatchedCuts`' bytes, as `StatedMatchedCuts`' bytes
        /// (matched_cuts.py's `stated`).
        fn matched_stated<'py>(
            &self,
            py: Python<'py>,
            hazard: &Bound<'py, PyAny>,
        ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
            let hazard: pdk_rust_proto::ledare::MatchedCuts =
                decoded(exact_bytes(hazard, "hazard")?, "an answer")?;
            let digits = PythonDigits::new(py);
            let found = self.cells.matched_stated(&hazard, &digits);
            digits.raised()?;
            let found = found.map_err(|f| self.failed(py, f))?;
            Ok(found
                .iter()
                .map(|s| PyBytes::new(py, &s.encode_to_vec()))
                .collect())
        }

        /// The routing over resistors' findings by `hazard`, exactly a
        /// `RoutingOverResistors`' bytes (resistor_routing.py's `findings`):
        /// passive_units.py's UnitError where the cell's strips aren't its
        /// resistors'.
        fn resistor_routing<'py>(
            &self,
            py: Python<'py>,
            hazard: &Bound<'py, PyAny>,
        ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
            let hazard: signoff_rust_proto::ledare::RoutingOverResistors =
                decoded(exact_bytes(hazard, "hazard")?, "an answer")?;
            let found = self
                .cells
                .resistor_routing(&hazard)
                .map_err(|f| self.failed(py, f))?;
            Ok(findings(py, &found))
        }

        /// How many devices of the block the butted taps hold
        /// (butted_taps.py's `held`).
        fn butted_held(&self, py: Python<'_>) -> PyResult<usize> {
            self.cells.butted_held().map_err(|f| self.failed(py, f))
        }

        /// The well bias's findings of the second rings by `hazard`, exactly
        /// a `WellBias`' bytes (well_bias.py's `ring_findings`).
        fn well_bias_rings<'py>(
            &self,
            py: Python<'py>,
            hazard: &Bound<'py, PyAny>,
        ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
            let hazard: WellBias = decoded(exact_bytes(hazard, "hazard")?, "an answer")?;
            let found = self
                .cells
                .well_bias_rings(&hazard)
                .map_err(|f| self.failed(py, f))?;
            Ok(findings(py, &found))
        }

        /// How many second rings the well bias holds (well_bias.py's
        /// `second_rings`).
        fn second_rings(&self, py: Python<'_>) -> PyResult<usize> {
            self.cells.second_rings().map_err(|f| self.failed(py, f))
        }

        /// The guard rings' findings by `hazard`, exactly a `GuardRings`'
        /// bytes (guard_rings.py's `findings`).
        fn guard_rings<'py>(
            &self,
            py: Python<'py>,
            hazard: &Bound<'py, PyAny>,
        ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
            let hazard: signoff_rust_proto::ledare::GuardRings =
                decoded(exact_bytes(hazard, "hazard")?, "an answer")?;
            let found = self
                .cells
                .guard_rings(&hazard)
                .map_err(|f| self.failed(py, f))?;
            Ok(findings(py, &found))
        }

        /// How many rings of the block the guard rings hold
        /// (guard_rings.py's `held`).
        fn guard_rings_held(&self) -> usize {
            self.cells.guard_rings_held()
        }

        /// The U-shaped diffusion's findings by `hazard`, exactly a
        /// `UShapedDiffusion`'s bytes (u_shaped_diffusion.py's `findings`),
        /// of the top's own fingers, found once.
        fn u_shaped_diffusion<'py>(
            &self,
            py: Python<'py>,
            hazard: &Bound<'py, PyAny>,
        ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
            let hazard: signoff_rust_proto::ledare::UShapedDiffusion =
                decoded(exact_bytes(hazard, "hazard")?, "an answer")?;
            let found = self
                .cells
                .u_shaped_diffusion(&hazard)
                .map_err(|f| self.failed(py, f))?;
            Ok(findings(py, &found))
        }

        /// How many pieces of the top's own COMP the U-shaped diffusion
        /// holds (u_shaped_diffusion.py's `held`).
        fn u_shaped_held(&self) -> usize {
            self.cells.u_shaped_held()
        }

        /// The source's distance to its taps' findings by `hazard`, exactly
        /// a `SourceTapDistance`'s bytes, and how many devices it holds
        /// (source_taps.py's `findings` and `held` of `sources`), of the
        /// rows and the taps drawn again through the rows' crate:
        /// source_taps.py's RebuildError where one isn't the cell's.
        fn source_taps<'py>(
            &self,
            py: Python<'py>,
            hazard: &Bound<'py, PyAny>,
        ) -> PyResult<(Vec<Bound<'py, PyBytes>>, usize)> {
            let hazard: signoff_rust_proto::ledare::SourceTapDistance =
                decoded(exact_bytes(hazard, "hazard")?, "an answer")?;
            let (found, held) = self
                .cells
                .source_taps(&hazard)
                .map_err(|f| self.failed(py, f))?;
            Ok((findings(py, &found), held))
        }
    }
}
