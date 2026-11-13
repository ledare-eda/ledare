//! `ic.ledare.layout._core`: the layout's geometric core, as the rows' port
//! moves it to Rust (proposals/rows_in_rust.md, "The extension"): the
//! rules, the spacing, the devices' drawing, the tap distance and the rows'
//! gaps and facing (`rows:placed`), which the routing lowering may import.
//! Each function converts Python's values and calls the crate that holds
//! the logic, which comes with its piece: the rules first, `Tech` of the
//! crate `tech`, which tech.py holds, and the judgment of a hazard's answer
//! of the crate `figures`, which figures.py calls.

#[pyo3::pymodule]
mod _core {
    use buffa::Message;
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::{PyIndexError, PyOverflowError, PyValueError, PyZeroDivisionError};
    use pyo3::prelude::*;
    use pyo3::pybacked::PyBackedStr;
    use pyo3::types::{PyList, PyTuple, PyType};
    use tech::{Error, LeastRows, Resistances, Reversing, TapError};

    /// The conductors that the electromigration check's network makes
    /// nodes of, not wires (`tech::NODE_LAYERS`).
    #[pyfunction]
    fn node_layers() -> Vec<&'static str> {
        tech::NODE_LAYERS.to_vec()
    }

    /// The words of the error where a hazard's answer gives no figures,
    /// else None: `answer` the name of the field of its oneof `answer`
    /// that is set, None where none is, and `empty_limits` whether its
    /// `limits` hold no figure (`figures::required`).
    #[pyfunction]
    fn figures_problem(
        pdk: &str,
        hazard: &str,
        answer: Option<&str>,
        empty_limits: bool,
    ) -> Option<String> {
        figures::required(pdk, hazard, answer, empty_limits).err()
    }

    /// Python's error for one of the rules': `error`, the caller's
    /// `TechError`, with the rules' words.
    fn raised(error: &Bound<'_, PyType>, failure: Error) -> PyErr {
        match failure {
            Error::Rules(message) => PyErr::from_type(error.clone(), message),
            Error::NoGrid => PyZeroDivisionError::new_err(failure.to_string()),
            Error::Overflow => PyOverflowError::new_err(failure.to_string()),
            Error::NoStep => PyIndexError::new_err(failure.to_string()),
        }
    }

    /// The rules' figures that `least_rows`, a collection of str, keeps at
    /// the PDK's least.
    fn least(least_rows: &Bound<'_, PyAny>) -> PyResult<LeastRows> {
        if least_rows.len()? == 0 {
            return Ok(LeastRows::default());
        }
        let names = least_rows
            .try_iter()?
            .map(|name| name?.extract::<PyBackedStr>().map_err(PyErr::from))
            .collect::<PyResult<Vec<_>>>()?;
        Ok(LeastRows::of(names.iter().map(|name| &**name)))
    }

    /// The layout rules of a PDK (`tech::Tech`), from its descriptor's
    /// bytes, which raise `error` where a rule is missing. Where tech.py's
    /// method returns a message of the descriptor, this returns its index.
    #[pyclass(frozen)]
    struct Tech {
        tech: tech::Tech,
        error: Py<PyType>,
    }

    impl Tech {
        fn fail(&self, py: Python<'_>, failure: Error) -> PyErr {
            raised(self.error.bind(py), failure)
        }

        fn check<T>(&self, py: Python<'_>, found: Result<T, Error>) -> PyResult<T> {
            found.map_err(|failure| self.fail(py, failure))
        }

        fn tapped<T>(&self, py: Python<'_>, found: Result<T, TapError<PyErr>>) -> PyResult<T> {
            found.map_err(|failure| match failure {
                TapError::Tech(failure) => self.fail(py, failure),
                TapError::WellSpace(error) => error,
            })
        }
    }

    /// A reach's well space, in nm, as `well_space` gives it.
    fn measured(well_space: &Bound<'_, PyAny>, within: i64) -> PyResult<f64> {
        well_space
            .call1((within,))?
            .extract::<f64>()
            .map_err(PyErr::from)
    }

    #[pymethods]
    impl Tech {
        #[new]
        fn new(descriptor: &[u8], error: &Bound<'_, PyType>) -> PyResult<Self> {
            let pdk = Pdk::decode_from_slice(descriptor).map_err(|e| {
                PyValueError::new_err(format!("the descriptor doesn't decode: {e}"))
            })?;
            let tech = tech::Tech::new(pdk).map_err(|failure| raised(error, failure))?;
            Ok(Tech {
                tech,
                error: error.clone().unbind(),
            })
        }

        fn snap_up(&self, py: Python<'_>, value: i64) -> PyResult<i64> {
            self.check(py, self.tech.snap_up(value))
        }

        fn snap_down(&self, py: Python<'_>, value: i64) -> PyResult<i64> {
            self.check(py, self.tech.snap_down(value))
        }

        fn has(&self, layer: &str) -> bool {
            self.tech.has(layer)
        }

        fn layer(&self, py: Python<'_>, name: &str) -> PyResult<usize> {
            self.check(py, self.tech.layer_index(name))
        }

        fn width(&self, py: Python<'_>, layer: &str) -> PyResult<i64> {
            self.check(py, self.tech.width(layer))
        }

        fn relaxed_width(&self, py: Python<'_>, layer: &str) -> PyResult<Option<i64>> {
            self.check(py, self.tech.relaxed_width(layer))
        }

        fn relaxed_end_cap(&self, py: Python<'_>) -> PyResult<Option<i64>> {
            self.check(py, self.tech.relaxed_end_cap())
        }

        fn relaxed_enclosure(
            &self,
            py: Python<'_>,
            layer: &str,
            cut: &str,
        ) -> PyResult<Option<(i64, i64)>> {
            let found = self.check(py, self.tech.relaxed_enclosure(layer, cut))?;
            Ok(found.map(|e| (e.sides, e.ends)))
        }

        fn relaxed_space(
            &self,
            py: Python<'_>,
            layer: &str,
            other: Option<&str>,
            least_rows: &Bound<'_, PyAny>,
        ) -> PyResult<Option<i64>> {
            let least = least(least_rows)?;
            self.check(py, self.tech.relaxed_space(layer, other, least))
        }

        fn drawn_space(
            &self,
            py: Python<'_>,
            layer: &str,
            other: Option<&str>,
            least_rows: &Bound<'_, PyAny>,
        ) -> PyResult<i64> {
            let least = least(least_rows)?;
            self.check(py, self.tech.drawn_space(layer, other, least))
        }

        fn relaxed_step_end(
            &self,
            py: Python<'_>,
            end: i64,
            least_rows: &Bound<'_, PyAny>,
        ) -> PyResult<i64> {
            let least = least(least_rows)?;
            self.check(py, self.tech.relaxed_step_end(end, least))
        }

        fn space(&self, py: Python<'_>, layer: &str, other: Option<&str>) -> PyResult<i64> {
            self.check(py, self.tech.space(layer, other))
        }

        fn wide_space(&self, py: Python<'_>, layer: &str, width: i64) -> PyResult<i64> {
            self.check(py, self.tech.wide_space(layer, width))
        }

        fn area(&self, py: Python<'_>, layer: &str) -> PyResult<i64> {
            self.check(py, self.tech.area(layer))
        }

        fn enclosure(&self, py: Python<'_>, layer: &str, other: &str) -> PyResult<(i64, i64)> {
            let found = self.check(py, self.tech.enclosure(layer, other))?;
            Ok((found.sides, found.ends))
        }

        fn extension(&self, py: Python<'_>, layer: &str, other: &str) -> PyResult<i64> {
            self.check(py, self.tech.extension(layer, other))
        }

        fn cut(&self, py: Python<'_>, name: &str) -> PyResult<usize> {
            self.check(py, self.tech.cut_index(name))
        }

        fn cut_between(&self, py: Python<'_>, below: &str, above: &str) -> PyResult<usize> {
            self.check(py, self.tech.cut_between(below, above))
        }

        fn conductors(&self) -> Vec<&str> {
            self.tech.conductors()
        }

        fn stack(&self, py: Python<'_>, bottom: &str, top: &str) -> PyResult<Vec<usize>> {
            self.check(py, self.tech.stack(bottom, top))
        }

        fn connects(&self, py: Python<'_>, cut: &str) -> PyResult<Vec<&str>> {
            self.check(py, self.tech.connects(cut))
        }

        fn end_pad_layers(&self, py: Python<'_>, cut: &str) -> PyResult<Vec<&str>> {
            let found = self.check(py, self.tech.end_pad_layers(cut))?;
            Ok(found.iter().map(String::as_str).collect())
        }

        fn is_cut(&self, layer: &str) -> bool {
            self.tech.is_cut(layer)
        }

        fn is_conductor(&self, layer: &str) -> bool {
            self.tech.is_conductor(layer)
        }

        fn conducting(&self) -> Vec<&str> {
            self.tech.conducting().collect()
        }

        fn wires(&self) -> Vec<&str> {
            self.tech.wires()
        }

        fn tap_distance(
            &self,
            py: Python<'_>,
            device_class: &str,
            well_space: &Bound<'_, PyAny>,
        ) -> PyResult<i64> {
            let mut measure = |within: i64| measured(well_space, within);
            self.tapped(py, self.tech.tap_distance(device_class, &mut measure))
        }

        fn tap_limits<'py>(
            &self,
            py: Python<'py>,
            device_class: &str,
            well_space: &Bound<'py, PyAny>,
        ) -> PyResult<Bound<'py, PyList>> {
            let mut measure = |within: i64| measured(well_space, within);
            let limits = self.tapped(py, self.tech.tap_limits(device_class, &mut measure))?;
            let limits = limits
                .into_iter()
                .map(|(allowed, needs)| {
                    let needs = PyTuple::new(py, needs)?.into_any();
                    PyTuple::new(py, [allowed.into_pyobject(py)?.into_any(), needs])
                })
                .collect::<PyResult<Vec<_>>>()?;
            PyList::new(py, limits)
        }

        fn holds_matched_cuts(&self, py: Python<'_>) -> PyResult<bool> {
            self.check(py, self.tech.holds_matched_cuts())
        }

        fn matched_enclosure(&self, py: Python<'_>, layer: &str, cut: &str) -> PyResult<i64> {
            self.check(py, self.tech.matched_enclosure(layer, cut))
        }

        fn current_limits(&self) -> bool {
            self.tech.current_limits()
        }

        fn unlimited(&self) -> Vec<&str> {
            self.tech.unlimited().iter().map(String::as_str).collect()
        }

        fn limit_column(&self, py: Python<'_>, temperature_c: f64) -> PyResult<usize> {
            self.check(py, self.tech.limit_column(temperature_c))
        }

        fn current_limit(
            &self,
            py: Python<'_>,
            layer: &str,
            temperature_c: f64,
            below: &str,
        ) -> PyResult<f64> {
            self.check(py, self.tech.current_limit(layer, temperature_c, below))
        }

        fn gives(
            &self,
            py: Python<'_>,
            layer: &str,
            temperature_c: f64,
            figure: &str,
            below: &str,
        ) -> PyResult<bool> {
            let figure = reversing(figure)?;
            self.check(py, self.tech.gives(layer, temperature_c, figure, below))
        }

        fn reversing_limit(
            &self,
            py: Python<'_>,
            layer: &str,
            temperature_c: f64,
            figure: &str,
            below: &str,
        ) -> PyResult<f64> {
            let figure = reversing(figure)?;
            let found = self
                .tech
                .reversing_limit(layer, temperature_c, figure, below);
            self.check(py, found)
        }

        fn resistance(
            &self,
            py: Python<'_>,
            layer: &str,
            corner: &str,
            below: &str,
            implant: &str,
        ) -> PyResult<f64> {
            let corner = match corner {
                "typical" => Resistances::Typical,
                "high" => Resistances::High,
                "low" => Resistances::Low,
                _ => {
                    return Err(PyValueError::new_err(format!(
                        "no resistances {corner:?}: typical, high or low"
                    )));
                }
            };
            self.check(py, self.tech.resistance(layer, corner, below, implant))
        }
    }

    fn reversing(figure: &str) -> PyResult<Reversing> {
        match figure {
            "bidirectional" => Ok(Reversing::Bidirectional),
            "rms" => Ok(Reversing::Rms),
            _ => Err(PyValueError::new_err(format!(
                "no figure {figure:?} of a current that reverses: bidirectional or rms"
            ))),
        }
    }
}
