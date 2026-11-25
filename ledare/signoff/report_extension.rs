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

#[pyo3::pymodule]
mod _report {
    use std::collections::HashMap;

    use buffa::{DecodeOptions, Message};
    use circuit_rust_proto::ledare::{Device, Package};
    use model_bins_rust_proto::ledare::ModelBins;
    use pyo3::exceptions::{
        PyIndexError, PyKeyError, PyRecursionError, PyTypeError, PyValueError, PyZeroDivisionError,
    };
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyType};
    use report_rust_proto::ledare::SignoffFinding;
    use signoff_report::Answer;
    use signoff_rust_proto::ledare::{
        DeviceSizes, MosCapacitorArea, SpeedCriticalFanout, WellBias,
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
}
