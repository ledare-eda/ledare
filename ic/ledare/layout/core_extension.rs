//! `ic.ledare.layout._core`: the layout's geometric core, as the rows' port
//! moves it to Rust (proposals/rows_in_rust.md, "The extension"): the
//! rules, the spacing, the devices' drawing, the tap distance and the rows'
//! gaps and facing (`rows:placed`), which the routing lowering may import.
//! Each function converts Python's values and calls the crate that holds
//! the logic, which comes with its piece: the rules first, `Tech` of the
//! crate `tech`, which tech.py holds, and the judgment of a hazard's answer
//! of the crate `figures`, which figures.py calls; then geometry's
//! algorithms over many rectangles, of the crate `geometry`, and the
//! spacing, of the crate `spacing`, which geometry.py and spacing.py call.
//!
//! A rectangle crosses as Python's `Rect`, whose four ints this reads once
//! each, and a shape as Python's `Shape`, of which this reads the layer, the
//! rectangle and the net: no copy of them is made in Python to cross, and
//! the strs are read where Python holds them. A sequence of them is read
//! in its order, as Python's loop read it, and `covered` and `joined` read
//! no further than to where they have their answer.

#[pyo3::pymodule]
mod _core {
    use buffa::Message;
    use geometry::{Rect, Within};
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::{PyIndexError, PyOverflowError, PyValueError, PyZeroDivisionError};
    use pyo3::intern;
    use pyo3::prelude::*;
    use pyo3::pybacked::PyBackedStr;
    use pyo3::types::{PyIterator, PyList, PyTuple, PyType};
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
            .map(|name| name?.extract::<PyBackedStr>())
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
        well_space.call1((within,))?.extract::<f64>()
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

    /// A `Rect`'s four ints.
    fn rect(rect: &Bound<'_, PyAny>) -> PyResult<Rect> {
        let py = rect.py();
        Ok(Rect::new(
            rect.getattr(intern!(py, "x0"))?.extract()?,
            rect.getattr(intern!(py, "y0"))?.extract()?,
            rect.getattr(intern!(py, "x1"))?.extract()?,
            rect.getattr(intern!(py, "y1"))?.extract()?,
        ))
    }

    /// An iterable's `Rect`s, in its order.
    fn rects(rects: &Bound<'_, PyAny>) -> PyResult<Vec<Rect>> {
        rects.try_iter()?.map(|r| rect(&r?)).collect()
    }

    /// A `Within` by its index in geometry.py's `_WITHIN`.
    fn within_index(within: Within) -> u8 {
        match within {
            Within::In => 0,
            Within::Out => 1,
            Within::Across => 2,
        }
    }

    /// Whether the union of `ring` encloses `inner` (`geometry::encloses`).
    #[pyfunction]
    fn encloses(ring: &Bound<'_, PyAny>, inner: &Bound<'_, PyAny>) -> PyResult<bool> {
        Ok(geometry::encloses(&rects(ring)?, &rect(inner)?))
    }

    /// The area that `rects` cover together (`geometry::union_area`).
    #[pyfunction]
    fn union_area(rects: &Bound<'_, PyAny>) -> PyResult<i128> {
        geometry::union_area(&self::rects(rects)?)
            .ok_or_else(|| PyOverflowError::new_err("an area past 128 bits"))
    }

    /// Whether the union of `actual` covers `rect` (`geometry::covered`),
    /// reading `actual` no further than to where it does.
    #[pyfunction]
    fn covered(rect: &Bound<'_, PyAny>, actual: &Bound<'_, PyAny>) -> PyResult<bool> {
        let read = actual.try_iter()?.map(|r| self::rect(&r?));
        geometry::covered(&self::rect(rect)?, read)
    }

    /// How `rect` lies against the union of `region` (`geometry::within`),
    /// by its index in geometry.py's `_WITHIN`.
    #[pyfunction]
    fn within(rect: &Bound<'_, PyAny>, region: &Bound<'_, PyAny>) -> PyResult<u8> {
        let found = geometry::within(&self::rect(rect)?, &rects(region)?);
        Ok(within_index(found))
    }

    /// `rects`' indices grouped by touch (`geometry::regions`).
    #[pyfunction]
    fn regions(rects: &Bound<'_, PyAny>) -> PyResult<Vec<Vec<usize>>> {
        Ok(geometry::regions(&self::rects(rects)?))
    }

    /// Whether `a` and `b` are parts of one conductor of `actual`
    /// (`geometry::joined`), reading `actual` as `covered` does, and not at
    /// all where they touch.
    #[pyfunction]
    fn joined(
        a: &Bound<'_, PyAny>,
        b: &Bound<'_, PyAny>,
        actual: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        geometry::joined(&rect(a)?, &rect(b)?, lazily(actual))
    }

    /// An iterable's `Rect`s, in its order, its iterator made when the
    /// first is asked for: none where none is.
    fn lazily<'py>(rects: &Bound<'py, PyAny>) -> impl Iterator<Item = PyResult<Rect>> + 'py {
        let rects = rects.clone();
        let mut items: Option<Bound<'py, PyIterator>> = None;
        std::iter::from_fn(move || {
            let items = match &mut items {
                Some(items) => items,
                None => match rects.try_iter() {
                    Ok(made) => items.insert(made),
                    Err(error) => return Some(Err(error)),
                },
            };
            items.next().map(|r| rect(&r?))
        })
    }

    /// The union of some rectangles and its connected parts
    /// (`geometry::Region`).
    #[pyclass(frozen)]
    struct Region {
        region: geometry::Region,
    }

    #[pymethods]
    impl Region {
        #[new]
        fn new(rects: &Bound<'_, PyAny>) -> PyResult<Self> {
            Ok(Region {
                region: geometry::Region::new(self::rects(rects)?),
            })
        }

        /// How `rect` lies against the union, by its index in geometry.py's
        /// `_WITHIN`, and the part that holds it, by its first rectangle's
        /// index, where it lies in it.
        fn lying(&self, rect: &Bound<'_, PyAny>) -> PyResult<(u8, Option<usize>)> {
            let (found, part) = self.region.lying(&self::rect(rect)?);
            Ok((within_index(found), part))
        }
    }

    /// What the spacing reads of a `Shape`, its strs where Python holds
    /// them.
    struct Read {
        layer: PyBackedStr,
        rect: Rect,
        net: PyBackedStr,
    }

    fn read(shapes: &Bound<'_, PyAny>) -> PyResult<Vec<Read>> {
        let py = shapes.py();
        shapes
            .try_iter()?
            .map(|shape| {
                let shape = shape?;
                Ok(Read {
                    layer: shape.getattr(intern!(py, "layer"))?.extract()?,
                    rect: rect(&shape.getattr(intern!(py, "rect"))?)?,
                    net: shape.getattr(intern!(py, "net"))?.extract()?,
                })
            })
            .collect()
    }

    fn shapes(read: &[Read]) -> Vec<spacing::Shape<'_>> {
        read.iter()
            .map(|r| spacing::Shape {
                layer: &r.layer,
                rect: r.rect,
                net: &r.net,
            })
            .collect()
    }

    /// A top plate's projections, each its layer and the index of the
    /// shape that it projects, from which spacing.py makes its `Obstacle`.
    fn plates(obstacles: &[spacing::Obstacle<'_>]) -> Vec<(String, usize)> {
        obstacles
            .iter()
            .filter(|o| o.plate)
            .map(|o| (o.layer.to_string(), o.of))
            .collect()
    }

    /// The least space between shapes on layers `a` and `b` of different
    /// cells (`spacing::layer_space`).
    #[pyfunction]
    fn layer_space(py: Python<'_>, tech: &Bound<'_, Tech>, a: &str, b: &str) -> PyResult<i64> {
        let tech = tech.get();
        tech.check(py, spacing::layer_space(&tech.tech, a, b))
    }

    /// A capacitor's top plates' projections (`spacing::plate_obstacles`).
    #[pyfunction]
    fn plate_obstacles(
        tech: &Bound<'_, Tech>,
        shapes: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(String, usize)>> {
        let read = read(shapes)?;
        let found = spacing::plate_obstacles(&tech.get().tech, &self::shapes(&read));
        Ok(plates(&found))
    }

    /// Shapes whose edges lie under a top plate
    /// (`spacing::plate_problems`).
    #[pyfunction]
    fn plate_problems(tech: &Bound<'_, Tech>, shapes: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
        let read = read(shapes)?;
        Ok(spacing::plate_problems(
            &tech.get().tech,
            &self::shapes(&read),
        ))
    }

    /// Bottom plates' spacing to unrelated metal on their layer, by the
    /// index of each shape (`spacing::capacitor_spaces`).
    #[pyfunction]
    fn capacitor_spaces(
        tech: &Bound<'_, Tech>,
        shapes: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(usize, i64)>> {
        let read = read(shapes)?;
        Ok(spacing::capacitor_spaces(
            &tech.get().tech,
            &self::shapes(&read),
        ))
    }

    /// The space that each of `shapes` keeps, in their order, and the top
    /// plates' projections (`spacing::obstacles_of`).
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn obstacles_of(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        shapes: &Bound<'_, PyAny>,
        least_rows: &Bound<'_, PyAny>,
    ) -> PyResult<(Vec<i64>, Vec<(String, usize)>)> {
        let tech = tech.get();
        let read = read(shapes)?;
        let found = spacing::obstacles_of(&tech.tech, &self::shapes(&read), least(least_rows)?);
        let found = tech.check(py, found)?;
        let spaces = found.iter().filter(|o| !o.plate).map(|o| o.space).collect();
        Ok((spaces, plates(&found)))
    }

    /// How far `right` must move right to keep the rules' space from `left`
    /// (`spacing::clearance`).
    #[pyfunction]
    fn clearance(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        left: &Bound<'_, PyAny>,
        right: &Bound<'_, PyAny>,
        least_rows: &Bound<'_, PyAny>,
    ) -> PyResult<i64> {
        let tech = tech.get();
        let (left, right) = (read(left)?, read(right)?);
        let least = least(least_rows)?;
        let found = spacing::clearance(&tech.tech, &shapes(&left), &shapes(&right), least);
        tech.check(py, found)
    }
}
