// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.layout._core`: the layout's geometric core, as the rows' port
//! moves it to Rust (proposals/done/rows_in_rust.md, "The extension"): the
//! rules, the spacing, the devices' drawing, the tap distance and the rows'
//! gaps and facing (`rows:placed`), which the routing lowering may import.
//! Each function converts Python's values and calls the crate that holds
//! the logic, which comes with its piece: the rules first, `Tech` of the
//! crate `tech`, which tech.py holds, and the judgment of a hazard's answer
//! of the crate `figures`, which figures.py calls; then geometry's
//! algorithms over many rectangles, of the crate `geometry`, and the
//! spacing, of the crate `spacing`, which geometry.py and spacing.py call;
//! then the devices' drawing, of the crate `devices`, which primitives.py,
//! mos.py and passives.py call; then the tap distance, of the crate
//! `taps`, which taps.py calls; then the layout's values themselves,
//! `Rect`, `Transform`, `Shape` and `Pin` (`PyRect`, ...), which geometry.py
//! and cell.py give (proposals/layout_in_rust.md, step 2), and cell.py's
//! model, a placed cell's `Instance` (`cells`).
//!
//! A rectangle crosses as the `Rect` that it is, whose Rust value this
//! reads without a call of Python's, or, of any other object, by its four
//! ints; and a shape as the `Shape` that it is, of which this reads the
//! layer, the rectangle and the net: no copy of them is made in Python to
//! cross, and the strs are read where Python holds them. The rows'
//! extension, `_placement`, which doesn't link this one, reads a `Rect` by
//! its four ints, which its attributes give without a call (`PyRect`), and
//! gives back ints, of which the rows' Python makes `Rect`s: Python has one
//! `Rect`, this one's. A sequence of them is read
//! in its order, as Python's loop read it, and `covered` and `joined` read
//! no further than to where they have their answer. A row's `Group`, its
//! MOSFET, a `Dimensions` and the schematic's resistors, capacitors and
//! diodes are read so too, by their attributes, and the devices' drawings
//! come back as ints, strs, bools and tuples of them, of which the wrapper
//! makes Python's values: a shape as its layer, four ints and net. The tap
//! distance's drawing gives back the `Rect`s that it was given, and its
//! points cross as lists of floats.

#[pyo3::pymodule]
mod _core {
    use buffa::Message;
    use devices::mos::Group;
    use devices::passives::{Capacitor, Diode, Resistor};
    use devices::primitives::Stack;
    use geometry::{Rect, Within};
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::{
        PyAssertionError, PyIndexError, PyKeyError, PyOverflowError, PyRuntimeError,
        PyStopIteration, PyTypeError, PyValueError, PyZeroDivisionError,
    };
    use pyo3::intern;
    use pyo3::prelude::*;
    use pyo3::pybacked::PyBackedStr;
    use pyo3::sync::PyOnceLock;
    use pyo3::types::{PyBool, PyDict, PyInt, PyIterator, PyList, PyString, PyTuple, PyType};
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
        let words = failure.to_string();
        match failure.class() {
            ::tech::Class::TechError => PyErr::from_type(error.clone(), words),
            ::tech::Class::ZeroDivisionError => PyZeroDivisionError::new_err(words),
            ::tech::Class::OverflowError => PyOverflowError::new_err(words),
            ::tech::Class::IndexError => PyIndexError::new_err(words),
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
    /// Weakly referenced, so that the rows' placement keeps its own copy
    /// of the rules as long as these (rows/native.py's `rules`).
    #[pyclass(frozen, weakref)]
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

        fn end_pad_reach(&self, py: Python<'_>, layer: &str, cut: &str) -> PyResult<Option<i64>> {
            self.check(py, self.tech.end_pad_reach(layer, cut))
        }

        fn end_room_growth(&self, py: Python<'_>, layer: &str) -> PyResult<i64> {
            self.check(py, self.tech.end_room_growth(layer))
        }

        /// The ends of narrow lines of `layer` at the cut `cut` of layer
        /// `cut_layer` among `connected`, the cut's net's rectangles of
        /// `layer`, each line's end and its pad as four ints
        /// (`end_pads::candidates_at_cut`).
        #[allow(clippy::type_complexity)]
        fn end_pad_candidates(
            &self,
            py: Python<'_>,
            cut_layer: &str,
            cut: &Bound<'_, PyAny>,
            layer: &str,
            connected: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<((i64, i64, i64, i64), (i64, i64, i64, i64))>> {
            let cut = rect(cut)?;
            let connected = rects(connected)?;
            let found = self.check(
                py,
                end_pads::candidates_at_cut(&self.tech, cut_layer, &cut, layer, &connected),
            )?;
            let out = |r: Rect| (r.x0, r.y0, r.x1, r.y1);
            Ok(found
                .into_iter()
                .map(|c| (out(c.line), out(c.pad)))
                .collect())
        }

        fn is_cut(&self, layer: &str) -> bool {
            self.tech.is_cut(layer)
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

    /// A `Rect`'s four ints: its own, or, of any other object, its
    /// attributes'.
    fn rect(rect: &Bound<'_, PyAny>) -> PyResult<Rect> {
        if let Ok(value) = rect.cast::<PyRect>() {
            return Ok(value.get().rect);
        }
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

    /// The area that `rects` cover together (`geometry::union_area`), in
    /// O(n log n): of any object's ints, one inverted in y among them, in
    /// the scan's n², its area as the scan gave it, which no build gives,
    /// as Python's `Rect` refuses an empty one and the drawing clips with
    /// an overlap.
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

    // The layout's values (proposals/layout_in_rust.md, step 2): `Rect` and
    // `Transform`, which geometry.py gives, and `Shape` and `Pin`, which
    // cell.py gives, each the one implementation of its type, whose logic
    // is the crate `geometry`'s, as frozen as its dataclass was: made by
    // its fields, positional or by name, with their defaults; compared and
    // hashed by the fields that its dataclass compared, its hash Python's
    // of their tuple (`python_hash`), so that a set of them iterates in the
    // order that it did; written by `repr` as its dataclass wrote it;
    // copied and pickled as made again of its fields (`__reduce__`), a
    // pickle of one build's, for its processes; and matched by its fields
    // (`__match_args__`). An edge or a length past 64 bits is refused where a
    // value would hold it (OverflowError), and a scalar answer is exact,
    // Python's int of any size. Their Rust structs are
    // named for Python (`PyRect`), apart from the crates' copies of Shape's
    // and Pin's data (decisions/layout_library.md, "A value type's data may
    // be in both languages, ...").

    /// An int's hash, as Python's `hash` of it, for a value's tuple.
    fn int_hash(value: i64) -> i64 {
        python_hash::int(value)
    }

    /// A str's hash, Python's own.
    fn str_hash(text: &Py<PyString>, py: Python<'_>) -> PyResult<i64> {
        Ok(PyAnyMethods::hash(text.bind(py).as_any())? as i64)
    }

    /// Whether two strs are equal, as Python's tuple of them compares
    /// them: the same object, or by `==`.
    fn same(a: &Py<PyString>, b: &Py<PyString>, py: Python<'_>) -> PyResult<bool> {
        Ok(a.is(b) || PyAnyMethods::eq(a.bind(py).as_any(), b.bind(py))?)
    }

    /// An edge as a value holds it: an int, the one given where it is
    /// exactly one, and else the int of its `__index__` (a bool's, as its
    /// dataclass took it, or numpy's), refused past 64 bits, where Python's
    /// int went on, as no layout reaches (OverflowError), and a float
    /// refused, NaN too (TypeError).
    fn edge(value: &Bound<'_, PyAny>) -> PyResult<(i64, Py<PyInt>)> {
        let nm: i64 = value.extract().map_err(|error: PyErr| {
            if error.is_instance_of::<PyOverflowError>(value.py()) {
                edge_past_64_bits(value)
            } else {
                error
            }
        })?;
        let held = if value.is_exact_instance_of::<PyInt>() {
            value.cast::<PyInt>()?.clone().unbind()
        } else {
            nm.into_pyobject(value.py())?.unbind()
        };
        Ok((nm, held))
    }

    /// A `Rect`'s refusal of an edge, `value`, past its 64 bits.
    fn edge_past_64_bits(value: impl std::fmt::Display) -> PyErr {
        PyOverflowError::new_err(format!(
            "{value}: an edge past the 64 bits that a Rect holds"
        ))
    }

    /// The error of a value made past 64 bits, a `Rect`'s edge or a
    /// `Transform`'s offset, which neither holds, where Python's int went
    /// on, as no layout reaches.
    fn past_64_bits() -> PyErr {
        PyOverflowError::new_err("a coordinate past the 64 bits that a Rect or a Transform holds")
    }

    /// An int of 128 bits as Python's: within 64 bits, as nearly every
    /// one is, an int made of an i64, one allocation; past them, as PyO3
    /// makes it under the limited API, of its halves, two operations of
    /// Python's more.
    fn wide_int(py: Python<'_>, value: i128) -> Bound<'_, PyInt> {
        match i64::try_from(value) {
            Ok(within) => within
                .into_pyobject(py)
                .unwrap_or_else(|never| match never {}),
            Err(_) => value
                .into_pyobject(py)
                .unwrap_or_else(|never| match never {}),
        }
    }

    /// An unsigned int of 128 bits as Python's (`wide_int`).
    fn wide_uint(py: Python<'_>, value: u128) -> Bound<'_, PyInt> {
        match i64::try_from(value) {
            Ok(within) => within
                .into_pyobject(py)
                .unwrap_or_else(|never| match never {}),
            Err(_) => value
                .into_pyobject(py)
                .unwrap_or_else(|never| match never {}),
        }
    }

    /// An int of 128 bits that Python gives: read as an i64 where it is
    /// one, the common case, and else in its two halves; refused past 128
    /// bits (OverflowError).
    fn wide_arg(value: &Bound<'_, PyAny>) -> PyResult<i128> {
        match value.extract::<i64>() {
            Ok(within) => Ok(i128::from(within)),
            Err(error) if error.is_instance_of::<PyOverflowError>(value.py()) => value.extract(),
            Err(error) => Err(error),
        }
    }

    /// An argument that a call may leave out (`Given::ABSENT`): a value's
    /// field of a default, or a field that `replace` keeps. Given, it is of
    /// its type, which refuses None (TypeError), so that None is never
    /// taken for the default, as a dataclass kept None as given.
    struct Given<T>(Option<T>);

    impl<T> Given<T> {
        const ABSENT: Given<T> = Given(None);
    }

    impl<'a, 'py, T: FromPyObject<'a, 'py>> FromPyObject<'a, 'py> for Given<T> {
        type Error = T::Error;

        fn extract(value: Borrowed<'a, 'py, PyAny>) -> Result<Self, Self::Error> {
            T::extract(value).map(|given| Given(Some(given)))
        }
    }

    /// A str as a value holds it: the str itself, or, of a subclass, the
    /// exact str of its characters, so that a value holds no object that
    /// could refer back to it, and no cycle through it outlives the
    /// collector, which these types don't take part in.
    fn exact(text: Bound<'_, PyString>) -> PyResult<Py<PyString>> {
        if text.is_exact_instance_of::<PyString>() {
            return Ok(text.unbind());
        }
        let py = text.py();
        // SAFETY: `text` is a live str, whose characters
        // `PyUnicode_FromObject` copies into a new exact str, or which
        // fails with Python's error set.
        let copied = unsafe {
            Bound::from_owned_ptr_or_err(py, pyo3::ffi::PyUnicode_FromObject(text.as_ptr()))
        }?;
        Ok(copied.cast_into::<PyString>()?.unbind())
    }

    /// A str of a value's that defaults to "" (`Given::ABSENT`), held
    /// exactly (`exact`).
    fn or_empty(py: Python<'_>, text: Given<Bound<'_, PyString>>) -> PyResult<Py<PyString>> {
        match text.0 {
            Some(given) => exact(given),
            None => Ok(intern!(py, "").clone().unbind()),
        }
    }

    /// A str field of `replace`'s: the one given, held exactly, else the
    /// value's own.
    fn kept_str(
        py: Python<'_>,
        given: Given<Bound<'_, PyString>>,
        own: &Py<PyString>,
    ) -> PyResult<Py<PyString>> {
        match given.0 {
            Some(given) => exact(given),
            None => Ok(own.clone_ref(py)),
        }
    }

    /// A str's `repr`, as a dataclass writes a field.
    fn str_repr(text: &Py<PyString>, py: Python<'_>) -> PyResult<String> {
        Ok(text.bind(py).repr()?.to_str()?.to_owned())
    }

    /// Python's words of a bool.
    fn bool_words(value: bool) -> &'static str {
        if value { "True" } else { "False" }
    }

    /// An axis-aligned rectangle, in nm: x0 < x1 and y0 < y1
    /// (`geometry::Rect`), its edges also as the ints that Python reads,
    /// which its attributes give as they are, as fast as a slot's.
    #[pyclass(frozen, name = "Rect", module = "ledare.layout.geometry")]
    struct PyRect {
        rect: Rect,
        #[pyo3(get)]
        x0: Py<PyInt>,
        #[pyo3(get)]
        y0: Py<PyInt>,
        #[pyo3(get)]
        x1: Py<PyInt>,
        #[pyo3(get)]
        y1: Py<PyInt>,
    }

    impl PyRect {
        /// `rect` as Python's value, its edges made ints.
        fn value(py: Python<'_>, rect: Rect) -> PyResult<PyRect> {
            let int = |nm: i64| -> PyResult<Py<PyInt>> { Ok(nm.into_pyobject(py)?.unbind()) };
            Ok(PyRect {
                rect,
                x0: int(rect.x0)?,
                y0: int(rect.y0)?,
                x1: int(rect.x1)?,
                y1: int(rect.y1)?,
            })
        }

        /// Python's hash of the tuple of its edges, as its dataclass's.
        fn hashed(&self) -> i64 {
            let r = &self.rect;
            python_hash::tuple(&[
                int_hash(r.x0),
                int_hash(r.y0),
                int_hash(r.x1),
                int_hash(r.y1),
            ])
        }

        fn words(&self) -> String {
            let r = &self.rect;
            format!("Rect(x0={}, y0={}, x1={}, y1={})", r.x0, r.y0, r.x1, r.y1)
        }
    }

    /// cell.proto's `Rect`, the class of Python's module of it, which
    /// geometry.py, `Rect`'s module, depends on.
    static RECT_MESSAGE: PyOnceLock<Py<PyType>> = PyOnceLock::new();

    #[pymethods]
    impl PyRect {
        #[new]
        #[pyo3(signature = (x0: "int", y0: "int", x1: "int", y1: "int"))]
        fn new(
            x0: &Bound<'_, PyAny>,
            y0: &Bound<'_, PyAny>,
            x1: &Bound<'_, PyAny>,
            y1: &Bound<'_, PyAny>,
        ) -> PyResult<Self> {
            let (a, x0) = edge(x0)?;
            let (b, y0) = edge(y0)?;
            let (c, x1) = edge(x1)?;
            let (d, y1) = edge(y1)?;
            Ok(PyRect {
                rect: Rect::checked(a, b, c, d).map_err(emptied)?,
                x0,
                y0,
                x1,
                y1,
            })
        }

        /// A rectangle of the given size, centred on (x, y). Odd sizes put
        /// the extra nanometer on the high side.
        #[staticmethod]
        fn centered(py: Python<'_>, x: i64, y: i64, width: i64, height: i64) -> PyResult<PyRect> {
            let found = Rect::checked_centered(x, y, width, height).ok_or_else(past_64_bits)?;
            PyRect::value(py, found.map_err(emptied)?)
        }

        /// The smallest rectangle containing all of `rects`, which is
        /// refused where it is empty, as one of objects with sides, not
        /// `Rect`s, can be.
        #[staticmethod]
        fn bounding(py: Python<'_>, rects: &Bound<'_, PyAny>) -> PyResult<PyRect> {
            let found = Rect::bounding(self::rects(rects)?)
                .ok_or_else(|| PyValueError::new_err("no rectangles to bound"))?;
            let found = Rect::checked(found.x0, found.y0, found.x1, found.y1).map_err(emptied)?;
            PyRect::value(py, found)
        }

        /// The rectangle of cell.proto's `rect`, a message's or any
        /// object's four ints.
        #[staticmethod]
        fn of(rect: &Bound<'_, PyAny>) -> PyResult<PyRect> {
            let py = rect.py();
            PyRect::new(
                &rect.getattr(intern!(py, "x0"))?,
                &rect.getattr(intern!(py, "y0"))?,
                &rect.getattr(intern!(py, "x1"))?,
                &rect.getattr(intern!(py, "y1"))?,
            )
        }

        /// The rectangle as cell.proto's message.
        fn proto<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
            let message = RECT_MESSAGE.import(py, "ledare.layout.cell_pb2", "Rect")?;
            let fields = PyDict::new(py);
            fields.set_item(intern!(py, "x0"), self.x0.bind(py))?;
            fields.set_item(intern!(py, "y0"), self.y0.bind(py))?;
            fields.set_item(intern!(py, "x1"), self.x1.bind(py))?;
            fields.set_item(intern!(py, "y1"), self.y1.bind(py))?;
            message.call((), Some(&fields))
        }

        /// The width, exact, as Python's ints gave it (`spans`).
        #[getter]
        fn width<'py>(&self, py: Python<'py>) -> Bound<'py, PyInt> {
            wide_int(py, self.rect.spans().0)
        }

        /// The height, exact (`spans`).
        #[getter]
        fn height<'py>(&self, py: Python<'py>) -> Bound<'py, PyInt> {
            wide_int(py, self.rect.spans().1)
        }

        /// The area, exact, past 64 bits too (`wide_area`).
        #[getter]
        fn area<'py>(&self, py: Python<'py>) -> Bound<'py, PyInt> {
            wide_uint(py, self.rect.wide_area())
        }

        /// The centre's x, rounded down.
        #[getter]
        fn cx(&self) -> i64 {
            self.rect.cx()
        }

        /// The centre's y, rounded down.
        #[getter]
        fn cy(&self) -> i64 {
            self.rect.cy()
        }

        /// The rectangle moved by (dx, dy), refused where an edge passes 64
        /// bits (OverflowError), as a `Rect` made there is.
        fn moved(&self, py: Python<'_>, dx: i64, dy: i64) -> PyResult<PyRect> {
            PyRect::value(
                py,
                self.rect.checked_moved(dx, dy).ok_or_else(past_64_bits)?,
            )
        }

        /// The rectangle grown by `by` on every side, or by `by` left and
        /// right and `y` at the top and bottom.
        #[pyo3(signature = (by, y = None))]
        fn grown(&self, py: Python<'_>, by: i64, y: Option<i64>) -> PyResult<PyRect> {
            let found = self
                .rect
                .checked_grown(by, y.unwrap_or(by))
                .ok_or_else(past_64_bits)?;
            PyRect::value(py, found.map_err(emptied)?)
        }

        /// The bounding rectangle of both.
        fn union(&self, py: Python<'_>, other: &Bound<'_, PyRect>) -> PyResult<PyRect> {
            PyRect::value(py, self.rect.union(&other.get().rect))
        }

        /// Whether the rectangles share area.
        fn overlaps(&self, other: &Bound<'_, PyRect>) -> bool {
            self.rect.overlaps(&other.get().rect)
        }

        /// Whether the rectangles share area or a stretch of edge, which
        /// joins shapes on one layer. Corners alone don't.
        fn touches(&self, other: &Bound<'_, PyRect>) -> bool {
            self.rect.touches(&other.get().rect)
        }

        fn contains(&self, other: &Bound<'_, PyRect>) -> bool {
            self.rect.contains(&other.get().rect)
        }

        /// The Euclidean distance between the rectangles; 0 if they touch
        /// or overlap: the square root of `squared_distance`, correctly
        /// rounded, of its int rounded to a float, as `math.sqrt` takes it.
        fn distance(&self, other: &Bound<'_, PyRect>) -> PyResult<f64> {
            match self.rect.distance(&other.get().rect) {
                Some(found) => Ok(found),
                None => Ok(self
                    .squared_distance(other.py(), other)?
                    .extract::<f64>()?
                    .sqrt()),
            }
        }

        /// The square of `distance`, exact: what a comparison of the
        /// distance with a length in whole nm reads, `d * d` for `d`. Past
        /// 128 bits, as no layout's is, Python's ints sum the squares of
        /// the gaps (`geometry::Rect::gaps`), as they summed them before.
        fn squared_distance<'py>(
            &self,
            py: Python<'py>,
            other: &Bound<'py, PyRect>,
        ) -> PyResult<Bound<'py, PyInt>> {
            let other = &other.get().rect;
            if let Some(square) = self.rect.squared_distance(other) {
                return Ok(wide_uint(py, square));
            }
            let (dx, dy) = self.rect.gaps(other);
            let (dx, dy) = (dx.into_pyobject(py)?, dy.into_pyobject(py)?);
            Ok(dx.mul(&dx)?.add(dy.mul(&dy)?)?.cast_into::<PyInt>()?)
        }

        fn __str__(&self) -> String {
            self.rect.to_string()
        }

        fn __repr__(&self) -> String {
            self.words()
        }

        fn __hash__(&self) -> isize {
            self.hashed() as isize
        }

        fn __eq__(&self, other: &Bound<'_, PyRect>) -> bool {
            self.rect == other.get().rect
        }

        fn __ne__(&self, other: &Bound<'_, PyRect>) -> bool {
            self.rect != other.get().rect
        }

        fn __lt__(&self, other: &Bound<'_, PyRect>) -> bool {
            self.rect < other.get().rect
        }

        fn __le__(&self, other: &Bound<'_, PyRect>) -> bool {
            self.rect <= other.get().rect
        }

        fn __gt__(&self, other: &Bound<'_, PyRect>) -> bool {
            self.rect > other.get().rect
        }

        fn __ge__(&self, other: &Bound<'_, PyRect>) -> bool {
            self.rect >= other.get().rect
        }

        #[allow(clippy::type_complexity)]
        fn __reduce__<'py>(
            slf: &Bound<'py, Self>,
        ) -> (
            Bound<'py, PyType>,
            (Py<PyInt>, Py<PyInt>, Py<PyInt>, Py<PyInt>),
        ) {
            let py = slf.py();
            let r = slf.get();
            (
                slf.get_type(),
                (
                    r.x0.clone_ref(py),
                    r.y0.clone_ref(py),
                    r.x1.clone_ref(py),
                    r.y1.clone_ref(py),
                ),
            )
        }

        #[classattr]
        fn __match_args__() -> (&'static str, &'static str, &'static str, &'static str) {
            ("x0", "y0", "x1", "y1")
        }
    }

    /// Mirroring about the x axis (if `mirror`), then rotating
    /// counterclockwise by `rotation` degrees (0, 90, 180 or 270), then
    /// moving by (x, y): the transformation of a GDS reference
    /// (`geometry::Transform`).
    #[pyclass(frozen, name = "Transform", module = "ledare.layout.geometry")]
    struct PyTransform {
        transform: geometry::Transform,
    }

    impl From<geometry::Transform> for PyTransform {
        fn from(transform: geometry::Transform) -> Self {
            PyTransform { transform }
        }
    }

    #[pymethods]
    impl PyTransform {
        #[new]
        #[pyo3(signature = (x = 0, y = 0, rotation = 0, mirror = false))]
        fn new(x: i64, y: i64, rotation: i64, mirror: bool) -> PyResult<Self> {
            geometry::Transform::checked(x, y, rotation, mirror)
                .map(PyTransform::from)
                .map_err(|unturned| PyValueError::new_err(unturned.to_string()))
        }

        #[getter]
        fn x(&self) -> i64 {
            self.transform.x
        }

        #[getter]
        fn y(&self) -> i64 {
            self.transform.y
        }

        #[getter]
        fn rotation(&self) -> i64 {
            i64::from(self.transform.rotation)
        }

        #[getter]
        fn mirror(&self) -> bool {
            self.transform.mirror
        }

        /// Where the transformation puts (x, y), exact, as Python's ints
        /// gave it, of any point of 128 bits, as one that it put past 64
        /// bits is (`wide_point`); refused past 128 bits (OverflowError).
        #[pyo3(signature = (x: "int", y: "int"))]
        fn point<'py>(
            &self,
            x: &Bound<'py, PyAny>,
            y: &Bound<'py, PyAny>,
        ) -> PyResult<(Bound<'py, PyInt>, Bound<'py, PyInt>)> {
            let py = x.py();
            let (x, y) = self
                .transform
                .wide_point(wide_arg(x)?, wide_arg(y)?)
                .ok_or_else(|| PyOverflowError::new_err("a point past 128 bits"))?;
            Ok((wide_int(py, x), wide_int(py, y)))
        }

        /// `rect` where the transformation puts it, refused where an edge
        /// passes 64 bits (OverflowError), as a `Rect` made there is.
        fn rect(&self, py: Python<'_>, rect: &Bound<'_, PyRect>) -> PyResult<PyRect> {
            let found = self.transform.checked_rect(&rect.get().rect);
            PyRect::value(py, found.ok_or_else(past_64_bits)?)
        }

        /// This transformation followed by `outer`, refused where its
        /// offset passes 64 bits.
        fn then(&self, outer: &Bound<'_, PyTransform>) -> PyResult<PyTransform> {
            let found = self.transform.checked_then(&outer.get().transform);
            Ok(found.ok_or_else(past_64_bits)?.into())
        }

        /// The transformation that undoes this one: it takes where this one
        /// puts a point back to the point; refused where its offset passes
        /// 64 bits.
        fn inverse(&self) -> PyResult<PyTransform> {
            Ok(self
                .transform
                .checked_inverse()
                .ok_or_else(past_64_bits)?
                .into())
        }

        /// The transformation moved by (dx, dy), its mirror and its turn
        /// kept, as `Instance.move` moves an instance's; refused past 64
        /// bits.
        fn moved(&self, dx: i64, dy: i64) -> PyResult<PyTransform> {
            Ok(self
                .transform
                .checked_moved(dx, dy)
                .ok_or_else(past_64_bits)?
                .into())
        }

        fn __repr__(&self) -> String {
            let t = &self.transform;
            format!(
                "Transform(x={}, y={}, rotation={}, mirror={})",
                t.x,
                t.y,
                t.rotation,
                bool_words(t.mirror)
            )
        }

        fn __hash__(&self) -> isize {
            let t = &self.transform;
            python_hash::tuple(&[
                int_hash(t.x),
                int_hash(t.y),
                int_hash(i64::from(t.rotation)),
                python_hash::bool(t.mirror),
            ]) as isize
        }

        fn __eq__(&self, other: &Bound<'_, PyTransform>) -> bool {
            self.transform == other.get().transform
        }

        fn __ne__(&self, other: &Bound<'_, PyTransform>) -> bool {
            self.transform != other.get().transform
        }

        fn __reduce__<'py>(slf: &Bound<'py, Self>) -> (Bound<'py, PyType>, (i64, i64, i32, bool)) {
            let t = slf.get().transform;
            (slf.get_type(), (t.x, t.y, t.rotation, t.mirror))
        }

        #[classattr]
        fn __match_args__() -> (&'static str, &'static str, &'static str, &'static str) {
            ("x", "y", "rotation", "mirror")
        }
    }

    /// A rectangle on a layer, part of `net` ("" for implants and markers,
    /// for diffusion under a gate, and for a well until `Layout.finish`
    /// gives an n-well the net of its taps, `connectivity.well_nets`, as the
    /// cell names it, which joins nothing); in a cell that flattened a
    /// subcell of its block's stick diagram, the path of the subcell whose
    /// own drawing drew it (`scope`, cell.proto's `Shape.scope`), "" for the
    /// cell's own, which the readers of a statement or a record of a drawing
    /// take its shapes by. Its `source` and `scope` are out of its equality,
    /// its hash and, its scope, its `repr`, as what drew it changes no
    /// message that names it.
    #[pyclass(frozen, name = "Shape", module = "ledare.layout.cell")]
    struct PyShape {
        #[pyo3(get)]
        layer: Py<PyString>,
        #[pyo3(get)]
        rect: Py<PyRect>,
        #[pyo3(get)]
        net: Py<PyString>,
        /// cell.proto's `Shape.Source`.
        #[pyo3(get)]
        source: i32,
        #[pyo3(get)]
        relaxed_strip: bool,
        #[pyo3(get)]
        scope: Py<PyString>,
    }

    #[pymethods]
    impl PyShape {
        #[new]
        #[pyo3(
            signature = (
                layer,
                rect,
                net: "str" = Given::ABSENT,
                source = 0,
                relaxed_strip = false,
                scope: "str" = Given::ABSENT,
            ),
            text_signature = "(layer, rect, net='', source=0, relaxed_strip=False, scope='')"
        )]
        fn new<'py>(
            py: Python<'py>,
            layer: Bound<'py, PyString>,
            rect: Bound<'py, PyRect>,
            net: Given<Bound<'py, PyString>>,
            source: i32,
            relaxed_strip: bool,
            scope: Given<Bound<'py, PyString>>,
        ) -> PyResult<Self> {
            Ok(PyShape {
                layer: exact(layer)?,
                rect: rect.unbind(),
                net: or_empty(py, net)?,
                source,
                relaxed_strip,
                scope: or_empty(py, scope)?,
            })
        }

        /// The shape where `transform` puts it, refused where an edge
        /// passes 64 bits (OverflowError).
        fn transformed(
            &self,
            py: Python<'_>,
            transform: &Bound<'_, PyTransform>,
        ) -> PyResult<PyShape> {
            let moved = transform
                .get()
                .transform
                .checked_rect(&self.rect.get().rect);
            Ok(PyShape {
                layer: self.layer.clone_ref(py),
                rect: Py::new(py, PyRect::value(py, moved.ok_or_else(past_64_bits)?)?)?,
                net: self.net.clone_ref(py),
                source: self.source,
                relaxed_strip: self.relaxed_strip,
                scope: self.scope.clone_ref(py),
            })
        }

        /// The shape with the fields given changed, as
        /// `dataclasses.replace` made it of the dataclass; None is no
        /// field's (TypeError), never taken for one left out.
        #[allow(clippy::too_many_arguments)]
        #[pyo3(signature = (
            *,
            layer: "str" = Given::ABSENT,
            rect: "Rect" = Given::ABSENT,
            net: "str" = Given::ABSENT,
            source: "int" = Given::ABSENT,
            relaxed_strip: "bool" = Given::ABSENT,
            scope: "str" = Given::ABSENT,
        ))]
        fn replace<'py>(
            &self,
            py: Python<'py>,
            layer: Given<Bound<'py, PyString>>,
            rect: Given<Bound<'py, PyRect>>,
            net: Given<Bound<'py, PyString>>,
            source: Given<i32>,
            relaxed_strip: Given<bool>,
            scope: Given<Bound<'py, PyString>>,
        ) -> PyResult<PyShape> {
            Ok(PyShape {
                layer: kept_str(py, layer, &self.layer)?,
                rect: rect
                    .0
                    .map_or_else(|| self.rect.clone_ref(py), Bound::unbind),
                net: kept_str(py, net, &self.net)?,
                source: source.0.unwrap_or(self.source),
                relaxed_strip: relaxed_strip.0.unwrap_or(self.relaxed_strip),
                scope: kept_str(py, scope, &self.scope)?,
            })
        }

        fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
            Ok(format!(
                "Shape(layer={}, rect={}, net={}, source={}, relaxed_strip={})",
                str_repr(&self.layer, py)?,
                self.rect.get().words(),
                str_repr(&self.net, py)?,
                self.source,
                bool_words(self.relaxed_strip)
            ))
        }

        fn __hash__(&self, py: Python<'_>) -> PyResult<isize> {
            Ok(python_hash::tuple(&[
                str_hash(&self.layer, py)?,
                self.rect.get().hashed(),
                str_hash(&self.net, py)?,
                python_hash::bool(self.relaxed_strip),
            ]) as isize)
        }

        fn __eq__(&self, py: Python<'_>, other: &Bound<'_, PyShape>) -> PyResult<bool> {
            let other = other.get();
            Ok(same(&self.layer, &other.layer, py)?
                && self.rect.get().rect == other.rect.get().rect
                && same(&self.net, &other.net, py)?
                && self.relaxed_strip == other.relaxed_strip)
        }

        fn __ne__(&self, py: Python<'_>, other: &Bound<'_, PyShape>) -> PyResult<bool> {
            Ok(!self.__eq__(py, other)?)
        }

        #[allow(clippy::type_complexity)]
        fn __reduce__<'py>(
            slf: &Bound<'py, Self>,
        ) -> (
            Bound<'py, PyType>,
            (
                Py<PyString>,
                Py<PyRect>,
                Py<PyString>,
                i32,
                bool,
                Py<PyString>,
            ),
        ) {
            let py = slf.py();
            let s = slf.get();
            (
                slf.get_type(),
                (
                    s.layer.clone_ref(py),
                    s.rect.clone_ref(py),
                    s.net.clone_ref(py),
                    s.source,
                    s.relaxed_strip,
                    s.scope.clone_ref(py),
                ),
            )
        }

        #[classattr]
        fn __match_args__() -> (
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            &'static str,
        ) {
            ("layer", "rect", "net", "source", "relaxed_strip", "scope")
        }
    }

    /// A port of the cell's module on a conductor; where its metal is
    /// another drawing's, which the cell re-exports, a `pass_through`'s copy
    /// of a placed cell's pin (`Layout.pass_pin`), that drawing's path
    /// (`scope`, cell.proto's `Pin.scope`), "" for the cell's own, so that a
    /// cell that passes the pin on keeps the drawing that drew it; its scope
    /// out of its equality, its hash and its `repr`.
    #[pyclass(frozen, name = "Pin", module = "ledare.layout.cell")]
    struct PyPin {
        #[pyo3(get)]
        net: Py<PyString>,
        #[pyo3(get)]
        layer: Py<PyString>,
        #[pyo3(get)]
        rect: Py<PyRect>,
        #[pyo3(get)]
        scope: Py<PyString>,
    }

    #[pymethods]
    impl PyPin {
        #[new]
        #[pyo3(
            signature = (net, layer, rect, scope: "str" = Given::ABSENT),
            text_signature = "(net, layer, rect, scope='')"
        )]
        fn new<'py>(
            py: Python<'py>,
            net: Bound<'py, PyString>,
            layer: Bound<'py, PyString>,
            rect: Bound<'py, PyRect>,
            scope: Given<Bound<'py, PyString>>,
        ) -> PyResult<Self> {
            Ok(PyPin {
                net: exact(net)?,
                layer: exact(layer)?,
                rect: rect.unbind(),
                scope: or_empty(py, scope)?,
            })
        }

        /// The pin where `transform` puts it, refused where an edge passes
        /// 64 bits (OverflowError).
        fn transformed(
            &self,
            py: Python<'_>,
            transform: &Bound<'_, PyTransform>,
        ) -> PyResult<PyPin> {
            let moved = transform
                .get()
                .transform
                .checked_rect(&self.rect.get().rect);
            Ok(PyPin {
                net: self.net.clone_ref(py),
                layer: self.layer.clone_ref(py),
                rect: Py::new(py, PyRect::value(py, moved.ok_or_else(past_64_bits)?)?)?,
                scope: self.scope.clone_ref(py),
            })
        }

        /// The pin with the fields given changed, as `dataclasses.replace`
        /// made it of the dataclass; None is no field's (TypeError).
        #[pyo3(signature = (
            *,
            net: "str" = Given::ABSENT,
            layer: "str" = Given::ABSENT,
            rect: "Rect" = Given::ABSENT,
            scope: "str" = Given::ABSENT,
        ))]
        fn replace<'py>(
            &self,
            py: Python<'py>,
            net: Given<Bound<'py, PyString>>,
            layer: Given<Bound<'py, PyString>>,
            rect: Given<Bound<'py, PyRect>>,
            scope: Given<Bound<'py, PyString>>,
        ) -> PyResult<PyPin> {
            Ok(PyPin {
                net: kept_str(py, net, &self.net)?,
                layer: kept_str(py, layer, &self.layer)?,
                rect: rect
                    .0
                    .map_or_else(|| self.rect.clone_ref(py), Bound::unbind),
                scope: kept_str(py, scope, &self.scope)?,
            })
        }

        fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
            Ok(format!(
                "Pin(net={}, layer={}, rect={})",
                str_repr(&self.net, py)?,
                str_repr(&self.layer, py)?,
                self.rect.get().words()
            ))
        }

        fn __hash__(&self, py: Python<'_>) -> PyResult<isize> {
            Ok(python_hash::tuple(&[
                str_hash(&self.net, py)?,
                str_hash(&self.layer, py)?,
                self.rect.get().hashed(),
            ]) as isize)
        }

        fn __eq__(&self, py: Python<'_>, other: &Bound<'_, PyPin>) -> PyResult<bool> {
            let other = other.get();
            Ok(same(&self.net, &other.net, py)?
                && same(&self.layer, &other.layer, py)?
                && self.rect.get().rect == other.rect.get().rect)
        }

        fn __ne__(&self, py: Python<'_>, other: &Bound<'_, PyPin>) -> PyResult<bool> {
            Ok(!self.__eq__(py, other)?)
        }

        #[allow(clippy::type_complexity)]
        fn __reduce__<'py>(
            slf: &Bound<'py, Self>,
        ) -> (
            Bound<'py, PyType>,
            (Py<PyString>, Py<PyString>, Py<PyRect>, Py<PyString>),
        ) {
            let py = slf.py();
            let p = slf.get();
            (
                slf.get_type(),
                (
                    p.net.clone_ref(py),
                    p.layer.clone_ref(py),
                    p.rect.clone_ref(py),
                    p.scope.clone_ref(py),
                ),
            )
        }

        #[classattr]
        fn __match_args__() -> (&'static str, &'static str, &'static str, &'static str) {
            ("net", "layer", "rect", "scope")
        }
    }

    #[pymodule_export]
    use cells::{
        PyCellBase, PyFlat, PyInstance, PyInstances, PyInstancesIterator, PyPins, PyPinsIterator,
        PyShapes, PyShapesIterator, PySubcellsFlattening, PyWalk, cells_from_library,
    };

    /// cell.py's model, as the extension's types (proposals/layout_in_rust.md,
    /// step 2): a cell's geometry, `CellBase`, of which cell.py's `Cell` is
    /// made, its name, whether it is finished and its shapes, instances and
    /// pins, each a list of its own kind (`Shapes`, `Instances`, `Pins`),
    /// which the cell holds and gives as it held and gave a list; and
    /// `Instance`, a cell placed in another. The cell's records are its
    /// Python's, in its `__dict__`.
    mod cells {
        use super::{
            Given, PyPin, PyRect, PyShape, PyTransform, exact, exactly, past_64_bits, type_name,
        };
        use pyo3::exceptions::PyKeyError;
        use pyo3::exceptions::{PyIndexError, PyTypeError, PyValueError};
        use pyo3::inspect::{PyStaticConstant, PyStaticExpr, PyStaticOperator};
        use pyo3::prelude::*;
        use pyo3::pyclass::{PyTraverseError, PyVisit};
        use pyo3::sync::PyOnceLock;
        use pyo3::types::{PyBool, PyDict, PyList, PySlice, PyString, PyTuple, PyType};
        use pyo3::{PyTypeInfo, intern};
        use std::marker::PhantomData;

        /// cell.py's `Cell`, of which an instance's cell and parent are, and
        /// its `CellError`, which a misplaced instance raises.
        pub(super) static CELL: PyOnceLock<Py<PyType>> = PyOnceLock::new();
        static CELL_ERROR: PyOnceLock<Py<PyType>> = PyOnceLock::new();
        static DEEPCOPY: PyOnceLock<Py<PyAny>> = PyOnceLock::new();
        static LENGTH_HINT: PyOnceLock<Py<PyAny>> = PyOnceLock::new();
        static LIBRARY: PyOnceLock<Py<PyType>> = PyOnceLock::new();

        /// cell.py's `Cell`, as the stubs name it.
        const CELL_HINT: PyStaticExpr = PyStaticExpr::Attribute {
            value: &PyStaticExpr::Name {
                id: "ledare.layout.cell",
            },
            attr: "Cell",
        };

        /// A cell of cell.py's, given or given back: any object, which the
        /// stubs type as cell.py's `Cell` and the binding refuses otherwise,
        /// in its own words (`a_cell`).
        pub(super) struct CellObject(Py<PyAny>);

        impl<'a, 'py> FromPyObject<'a, 'py> for CellObject {
            type Error = PyErr;
            const INPUT_TYPE: PyStaticExpr = CELL_HINT;

            fn extract(value: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
                Ok(CellObject(value.to_owned().unbind()))
            }
        }

        impl<'py> IntoPyObject<'py> for CellObject {
            type Target = PyAny;
            type Output = Bound<'py, PyAny>;
            type Error = std::convert::Infallible;
            const OUTPUT_TYPE: PyStaticExpr = CELL_HINT;

            fn into_pyobject(
                self,
                py: Python<'py>,
            ) -> Result<Bound<'py, PyAny>, std::convert::Infallible> {
                Ok(self.0.into_bound(py))
            }
        }

        /// cell.py's cells by their names, as the stubs type them.
        pub(super) struct CellsByName<'py>(Bound<'py, PyDict>);

        impl<'py> IntoPyObject<'py> for CellsByName<'py> {
            type Target = PyDict;
            type Output = Bound<'py, PyDict>;
            type Error = std::convert::Infallible;
            const OUTPUT_TYPE: PyStaticExpr = PyStaticExpr::Subscript {
                value: &PyDict::TYPE_HINT,
                slice: &PyStaticExpr::Tuple {
                    elts: &[PyString::TYPE_HINT, CELL_HINT],
                },
            };

            fn into_pyobject(
                self,
                _py: Python<'py>,
            ) -> Result<Bound<'py, PyDict>, std::convert::Infallible> {
                Ok(self.0)
            }
        }

        /// Any object, which the stubs type as `T` and the binding refuses
        /// otherwise, in its own words, rather than PyO3's.
        struct Hinted<'py, T>(Bound<'py, PyAny>, PhantomData<T>);

        impl<'a, 'py, T: PyTypeInfo> FromPyObject<'a, 'py> for Hinted<'py, T> {
            type Error = PyErr;
            const INPUT_TYPE: PyStaticExpr = T::TYPE_HINT;

            fn extract(value: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
                Ok(Hinted(value.to_owned(), PhantomData))
            }
        }

        /// `value`, exactly cell.py's `Cell`: any other a TypeError that
        /// names its type and `what` it was given as.
        fn a_cell(value: CellObject, py: Python<'_>, what: &str) -> PyResult<Py<PyAny>> {
            let cells = CELL.import(py, "ledare.layout.cell", "Cell")?;
            Ok(exactly(value.0.into_bound(py), cells, what, "a Cell")?.unbind())
        }

        /// A name of the model's, `what`, a str, of a subclass held as its
        /// exact str (`exact`), as a `Shape`'s are: any other a TypeError
        /// that names its type.
        fn a_str(value: Hinted<'_, PyString>, what: &str) -> PyResult<Py<PyString>> {
            match value.0.cast_into::<PyString>() {
                Ok(name) => exact(name),
                Err(other) => Err(PyTypeError::new_err(format!(
                    "{what} must be a str, not {}",
                    type_name(&other.into_inner())?
                ))),
            }
        }

        /// An instance's transform, exactly a `Transform`, which can't be
        /// subclassed: any other a TypeError that names its type.
        fn a_transform(value: Hinted<'_, PyTransform>) -> PyResult<Py<PyTransform>> {
            match value.0.cast_into::<PyTransform>() {
                Ok(transform) => Ok(transform.unbind()),
                Err(other) => Err(PyTypeError::new_err(format!(
                    "an Instance's transform must be a Transform, not {}",
                    type_name(&other.into_inner())?
                ))),
            }
        }

        /// cell.py's `CellError` of `template` formatted with `values` by
        /// `str.format`, as the Python's f-string wrote the same values.
        fn cell_error<'py>(
            py: Python<'py>,
            template: &Bound<'py, PyString>,
            values: impl pyo3::call::PyCallArgs<'py>,
        ) -> PyErr {
            let made = || -> PyResult<PyErr> {
                let words = template.call_method1(intern!(py, "format"), values)?;
                let error = CELL_ERROR.import(py, "ledare.layout.cell", "CellError")?;
                Ok(PyErr::from_value(error.call1((words,))?))
            };
            made().unwrap_or_else(|error| error)
        }

        /// Whether `a` is `b` or equal to it, as a list compares its items
        /// (`PyObject_RichCompareBool`).
        fn same_or_equal(a: &Bound<'_, PyAny>, b: &Bound<'_, PyAny>) -> PyResult<bool> {
            Ok(a.is(b) || a.eq(b)?)
        }

        /// A list's index: an int, by its `__index__`, or a slice; any other
        /// a TypeError in a list's words.
        enum Key<'py> {
            At(isize),
            Slice(Bound<'py, PySlice>),
        }

        fn key<'py>(index: &Bound<'py, PyAny>) -> PyResult<Key<'py>> {
            let py = index.py();
            // SAFETY: `index` is a live object, whose type `PyIndex_Check`
            // reads, and of which `PyNumber_AsSsize_t` reads an int, or
            // fails with Python's error set, an IndexError past `isize`.
            if unsafe { pyo3::ffi::PyIndex_Check(index.as_ptr()) } != 0 {
                let at = unsafe {
                    pyo3::ffi::PyNumber_AsSsize_t(index.as_ptr(), pyo3::ffi::PyExc_IndexError)
                };
                if at == -1
                    && let Some(error) = PyErr::take(py)
                {
                    return Err(error);
                }
                return Ok(Key::At(at));
            }
            if let Ok(slice) = index.cast::<PySlice>() {
                return Ok(Key::Slice(slice.clone()));
            }
            // A list's own refusal of the index, in its words, which name the
            // index's type as CPython does (`tp_name`).
            match PyList::empty(py).as_any().get_item(index) {
                Err(refused) => Err(refused),
                Ok(_) => Err(PyTypeError::new_err(format!(
                    "list indices must be integers or slices, not {}",
                    type_name(index)?
                ))),
            }
        }

        /// `at` of a list of `len` items, counted from its end where
        /// negative; None past either end.
        fn position(at: isize, len: usize) -> Option<usize> {
            let at = if at < 0 {
                at.checked_add(isize::try_from(len).ok()?)?
            } else {
                at
            };
            usize::try_from(at).ok().filter(|&at| at < len)
        }

        /// A slice's start, stop and step, their `__index__`s read
        /// (`PySlice_Unpack`).
        fn unpacked(slice: &Bound<'_, PySlice>) -> PyResult<(isize, isize, isize)> {
            let (mut start, mut stop, mut step) = (0, 0, 0);
            // SAFETY: `slice` is a live slice, whose bounds
            // `PySlice_Unpack` reads into the three, or fails with Python's
            // error set.
            if unsafe {
                pyo3::ffi::PySlice_Unpack(slice.as_ptr(), &mut start, &mut stop, &mut step)
            } < 0
            {
                return Err(PyErr::fetch(slice.py()));
            }
            Ok((start, stop, step))
        }

        /// The positions of a slice, as `unpacked` read it, in a list of
        /// `len` items (`PySlice_AdjustIndices`): its start and stop
        /// clamped to the list, its step, and how many it picks.
        fn adjusted(
            (start, stop, step): (isize, isize, isize),
            len: usize,
        ) -> (isize, isize, isize, usize) {
            let (mut start, mut stop) = (start, stop);
            // SAFETY: `PySlice_AdjustIndices` only computes on the three.
            let count = unsafe {
                pyo3::ffi::PySlice_AdjustIndices(len as isize, &mut start, &mut stop, step)
            };
            (start, stop, step, count as usize)
        }

        /// The items' positions that an adjusted slice picks, in its order.
        fn picked(
            (start, _, step, count): (isize, isize, isize, usize),
        ) -> impl Iterator<Item = usize> {
            (0..count).map(move |k| (start + k as isize * step) as usize)
        }

        /// The range of a slice of step 1, `start` to `stop`, clamped to a
        /// list of `len` items, as a list's slice assignment clamps it
        /// (`list_ass_slice`).
        fn clamped(start: isize, stop: isize, len: usize) -> std::ops::Range<usize> {
            let len = len as isize;
            let low = start.clamp(0, len);
            let high = stop.clamp(low, len);
            low as usize..high as usize
        }

        /// A list of the model's, of one kind of item, as the stubs type
        /// what a cell's field of it may be set to and what extends it.
        trait Kind {
            const ASSIGNED: PyStaticExpr;
            const ITERABLE: PyStaticExpr;
        }

        /// Any object, which the stubs type as what a cell's field of the
        /// list `L` may be set to, and which `assigned` reads.
        struct Assigned<'py, L>(Bound<'py, PyAny>, PhantomData<L>);

        impl<'a, 'py, L: Kind> FromPyObject<'a, 'py> for Assigned<'py, L> {
            type Error = PyErr;
            const INPUT_TYPE: PyStaticExpr = L::ASSIGNED;

            fn extract(value: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
                Ok(Assigned(value.to_owned(), PhantomData))
            }
        }

        /// Any object, which the stubs type as an iterable of the list
        /// `L`'s items, and which `read` reads.
        struct Many<'py, L>(Bound<'py, PyAny>, PhantomData<L>);

        impl<'a, 'py, L: Kind> FromPyObject<'a, 'py> for Many<'py, L> {
            type Error = PyErr;
            const INPUT_TYPE: PyStaticExpr = L::ITERABLE;

            fn extract(value: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
                Ok(Many(value.to_owned(), PhantomData))
            }
        }

        /// The stamps that a list's items take as they change, one count of
        /// the process's, so that two stamps are equal only where nothing
        /// changed between them (`Tracked`).
        static STAMPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

        /// How many times an instance has been renamed in the process: an
        /// instances list's index of names (`Named`) stands while it does,
        /// as an instance in any number of lists can be renamed.
        static RENAMED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

        fn stamp() -> u64 {
            STAMPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        }

        /// A list's items, the stamp that they took when they last
        /// changed, and, of an instances list, the index of their names
        /// (`Named`): every change of them takes `&mut`, which takes a new
        /// stamp and drops the index, so that what was read of them stands
        /// while the stamp does, and no index outlives the items that it
        /// was made of, however the list's code or the extension's changes
        /// them.
        pub(super) struct Tracked<T> {
            value: T,
            stamp: u64,
            named: Option<Named>,
        }

        impl<T> Tracked<T> {
            fn new(value: T) -> Tracked<T> {
                Tracked {
                    value,
                    stamp: stamp(),
                    named: None,
                }
            }

            fn stamp(&self) -> u64 {
                self.stamp
            }

            /// The index of the items' names, where it stands: made of
            /// these items, none renamed since.
            fn named(&self) -> Option<&Named> {
                self.named.as_ref().filter(|named| {
                    named.renamed == RENAMED.load(std::sync::atomic::Ordering::SeqCst)
                })
            }
        }

        impl<T> Tracked<Vec<T>> {
            /// `item`, named `name` (its text's bytes), appended, the index
            /// kept where it stands.
            fn push_named(&mut self, item: T, name: Vec<u8>) {
                self.stamp = stamp();
                self.value.push(item);
                let renamed = RENAMED.load(std::sync::atomic::Ordering::SeqCst);
                match &mut self.named {
                    Some(named) if named.renamed == renamed => {
                        *named.counts.entry(name).or_insert(0) += 1;
                    }
                    _ => self.named = None,
                }
            }
        }

        impl<T: Default> Default for Tracked<T> {
            fn default() -> Tracked<T> {
                Tracked::new(T::default())
            }
        }

        impl<T> std::ops::Deref for Tracked<T> {
            type Target = T;

            fn deref(&self) -> &T {
                &self.value
            }
        }

        impl<T> std::ops::DerefMut for Tracked<T> {
            fn deref_mut(&mut self) -> &mut T {
                self.stamp = stamp();
                self.named = None;
                &mut self.value
            }
        }

        /// The names of an instances list's items, each as its text's
        /// bytes (UTF-8, a lone surrogate as "surrogatepass" writes it, so
        /// that two are equal where the strs are), with how many items have
        /// it, made when the instances' names had been renamed `renamed`
        /// times (`PyInstances::lacks_name`).
        pub(super) struct Named {
            renamed: u64,
            counts: std::collections::HashMap<Vec<u8>, usize>,
        }

        /// A list of the model's items of one kind, `$item`, which a cell
        /// holds as its field `$field`, as it held a list: given as it is,
        /// so that a name for it sees what the cell's changes do, and set
        /// to a new one, so that a name for the old one keeps it. It is a
        /// list's own subset, of the operations that the layout's code
        /// uses: its length and truth, `in`, its `repr`, `==` and `!=` with
        /// a list or a list of its kind, an item by an int, negative from
        /// its end, or a slice, which gives a new list; an item or a slice
        /// set, a slice by any number of items, an extended slice by as
        /// many as it has; `del` of either; `append`, `extend` and `+=` of
        /// any iterable, read whole and checked before any is added, so
        /// that a refusal adds none; and `remove`, by identity, then
        /// equality. Each item is exactly of the kind, any other a
        /// TypeError that names its type, and is held as it is given, so
        /// that it is the same object whenever it is read. It is iterated
        /// as a list is, live, by its position, so that an item appended
        /// while it is iterated is met. It compares as a built-in list
        /// does: a list's subclass on its right is compared as a list, its
        /// own `__eq__` unasked. What it is given to extend it by or assign
        /// is read as a list's `extend` and slice assignment read it, its
        /// length hint and errors too, then checked, then added, so that a
        /// refusal leaves it as it was. What a list has beyond these
        /// (`insert`, `pop`, `sort`, `+`, ordering, ...) it lacks, as no
        /// code used it, and it can't be hashed, as a list can't. It isn't
        /// checked against its cell's being finished, as a list never was.
        macro_rules! cell_list {
            (
                $list:ident, $iterator:ident, $item:ty,
                name: $name:literal, iterator: $iterator_name:literal,
                field: $field:literal, kind: $kind:literal
            ) => {
                #[doc = concat!(
                    "A cell's ", $kind, ", the list that it holds as its field (`cell_list`)."
                )]
                #[pyclass(name = $name, module = "ledare.layout.cell")]
                pub(super) struct $list {
                    items: Tracked<Vec<Py<$item>>>,
                }

                impl Kind for $list {
                    const ASSIGNED: PyStaticExpr = PyStaticExpr::BinOp {
                        left: &PyStaticExpr::BinOp {
                            left: &PyStaticExpr::Subscript {
                                value: &PyList::TYPE_HINT,
                                slice: &<$item as PyTypeInfo>::TYPE_HINT,
                            },
                            op: PyStaticOperator::BitOr,
                            right: &PyStaticExpr::Subscript {
                                value: &PyTuple::TYPE_HINT,
                                slice: &PyStaticExpr::Tuple {
                                    elts: &[
                                        <$item as PyTypeInfo>::TYPE_HINT,
                                        PyStaticExpr::Constant {
                                            value: PyStaticConstant::Ellipsis,
                                        },
                                    ],
                                },
                            },
                        },
                        op: PyStaticOperator::BitOr,
                        right: &<$list as PyTypeInfo>::TYPE_HINT,
                    };
                    const ITERABLE: PyStaticExpr = PyStaticExpr::Subscript {
                        value: &PyStaticExpr::Attribute {
                            value: &PyStaticExpr::Name {
                                id: "collections.abc",
                            },
                            attr: "Iterable",
                        },
                        slice: &<$item as PyTypeInfo>::TYPE_HINT,
                    };
                }

                impl $list {
                    /// `value`, exactly an item of the kind: any other a
                    /// TypeError that names its type.
                    fn item(value: &Bound<'_, PyAny>) -> PyResult<Py<$item>> {
                        match value.cast::<$item>() {
                            Ok(item) => Ok(item.clone().unbind()),
                            Err(_) => Err(PyTypeError::new_err(format!(
                                concat!($field, " must be ", $kind, ", not {}"),
                                type_name(value)?
                            ))),
                        }
                    }

                    /// Each item of `values`, read whole before any is
                    /// checked, each exactly of the kind: a list of the kind
                    /// as it stands, any other value made a list by Python's
                    /// `list`, as a list's `extend` reads it, its length hint
                    /// and its errors too. Where `refused` is given, as a
                    /// list's slice assignment words it, a value that can't
                    /// be iterated is that TypeError, and its iterator is
                    /// made a list (`PySequence_Fast`).
                    fn read(
                        values: &Bound<'_, PyAny>,
                        refused: Option<&'static str>,
                    ) -> PyResult<Vec<Py<$item>>> {
                        let py = values.py();
                        if let Ok(list) = values.cast::<$list>() {
                            return Ok(list.borrow().snapshot(py));
                        }
                        let listed = match refused {
                            None => PyList::type_object(py).call1((values,))?,
                            Some(words) => match values.try_iter() {
                                Ok(iterator) => PyList::type_object(py).call1((iterator,))?,
                                Err(error) if error.is_instance_of::<PyTypeError>(py) => {
                                    return Err(PyTypeError::new_err(words));
                                }
                                Err(error) => return Err(error),
                            },
                        };
                        let listed = listed.cast_into::<PyList>()?;
                        listed.iter().map(|item| Self::item(&item)).collect()
                    }

                    /// The items as they stand.
                    pub(super) fn snapshot(&self, py: Python<'_>) -> Vec<Py<$item>> {
                        self.items.iter().map(|item| item.clone_ref(py)).collect()
                    }

                    /// The item at `at`, of the list as it stands, if any.
                    fn at(slf: &Bound<'_, Self>, at: usize) -> Option<Py<$item>> {
                        let py = slf.py();
                        slf.borrow().items.get(at).map(|item| item.clone_ref(py))
                    }

                    /// Each item of `values`, read as a list's `extend` reads
                    /// it (`list_extend`), before any is checked, each exactly
                    /// of the kind: a list of the kind as it stands, a list's
                    /// or a tuple's items, or any other value's by its
                    /// iterator, after its length hint (`operator.length_hint`,
                    /// its errors raised), for which room is made as a list
                    /// makes it, a MemoryError where it can't be, unless the
                    /// list's length and the hint overflow together, which a
                    /// list ignores.
                    fn extending(
                        slf: &Bound<'_, Self>,
                        values: &Bound<'_, PyAny>,
                    ) -> PyResult<Vec<Py<$item>>> {
                        let py = values.py();
                        if let Ok(list) = values.cast::<$list>() {
                            return Ok(list.borrow().snapshot(py));
                        }
                        let mut read = Vec::new();
                        if values.is_exact_instance_of::<PyList>()
                            || values.is_exact_instance_of::<PyTuple>()
                        {
                            for item in values.try_iter()? {
                                read.push(item?);
                            }
                            return read.iter().map(Self::item).collect();
                        }
                        let mut iterator = values.try_iter()?;
                        let hint: isize = LENGTH_HINT
                            .import(py, "operator", "length_hint")?
                            .call1((values, 8))?
                            .extract()?;
                        let length = isize::try_from(slf.borrow().items.len())
                            .map_err(|_| pyo3::exceptions::PyMemoryError::new_err(()))?;
                        if length <= isize::MAX - hint {
                            let room = length + hint;
                            let fits = usize::try_from(room).is_ok_and(|room| {
                                room <= isize::MAX as usize / std::mem::size_of::<usize>()
                            });
                            if !fits || read.try_reserve(hint as usize).is_err() {
                                return Err(pyo3::exceptions::PyMemoryError::new_err(()));
                            }
                        }
                        // Item by item, so that nothing asks the iterator
                        // for a length hint of its own, as a collection
                        // would.
                        while let Some(item) = iterator.next() {
                            read.push(item?);
                        }
                        read.iter().map(Self::item).collect()
                    }

                    /// "[" and the items' `repr`s, joined by ", ", and "]",
                    /// as Python's text.
                    fn written<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyString>> {
                        let py = slf.py();
                        let reprs = PyList::empty(py);
                        let mut at = 0;
                        while let Some(item) = Self::at(slf, at) {
                            reprs.append(item.bind(py).repr()?)?;
                            at += 1;
                        }
                        let joined = intern!(py, ", ").call_method1(intern!(py, "join"), (reprs,))?;
                        Ok(intern!(py, "[{}]")
                            .call_method1(intern!(py, "format"), (joined,))?
                            .cast_into::<PyString>()?)
                    }

                    /// A cell's field set to `value`: a list of the kind
                    /// itself, shared, as a list assigned was, or exactly a
                    /// list or a tuple of the kind's items, read into a new
                    /// one, so that a later change to `value` isn't the
                    /// cell's; any other a TypeError that names its type.
                    pub(super) fn assigned(value: &Bound<'_, PyAny>) -> PyResult<Py<$list>> {
                        let py = value.py();
                        if let Ok(list) = value.cast::<$list>() {
                            return Ok(list.clone().unbind());
                        }
                        if !value.is_exact_instance_of::<PyList>()
                            && !value.is_exact_instance_of::<PyTuple>()
                        {
                            return Err(PyTypeError::new_err(format!(
                                concat!($field, " must be a list or a tuple, not {}"),
                                type_name(value)?
                            )));
                        }
                        Py::new(py, $list::of(Self::read(value, None)?))
                    }

                    /// A new, empty list of the kind.
                    pub(super) fn empty(py: Python<'_>) -> PyResult<Py<$list>> {
                        Py::new(py, $list::of(Vec::new()))
                    }

                    /// A list of the kind of `items`.
                    pub(super) fn of(items: Vec<Py<$item>>) -> $list {
                        $list {
                            items: Tracked::new(items),
                        }
                    }

                    /// Whether the list equals `other`, a list or a list of
                    /// the kind, as a list compares: their lengths, then
                    /// each pair of items as they stand, by `same_or_equal`;
                    /// None of any other value.
                    fn equal(slf: &Bound<'_, Self>, other: &Bound<'_, PyAny>) -> PyResult<Option<bool>> {
                        let py = slf.py();
                        let Some(theirs) = Self::length_of(other) else {
                            return Ok(None);
                        };
                        if slf.borrow().items.len() != theirs {
                            return Ok(Some(false));
                        }
                        let mut at = 0;
                        while let (Some(mine), Some(other)) = (Self::at(slf, at), Self::item_of(other, at)) {
                            if !same_or_equal(mine.bind(py).as_any(), &other)? {
                                return Ok(Some(false));
                            }
                            at += 1;
                        }
                        Ok(Some(Some(slf.borrow().items.len()) == Self::length_of(other)))
                    }

                    /// The length of `other`, a list or a list of the kind,
                    /// as it stands; None of any other value.
                    fn length_of(other: &Bound<'_, PyAny>) -> Option<usize> {
                        if let Ok(list) = other.cast::<$list>() {
                            return Some(list.borrow().items.len());
                        }
                        other.cast::<PyList>().ok().map(|list| list.len())
                    }

                    /// The item of `other`, a list or a list of the kind, at
                    /// `at`, as it stands, if any.
                    fn item_of<'py>(other: &Bound<'py, PyAny>, at: usize) -> Option<Bound<'py, PyAny>> {
                        if let Ok(list) = other.cast::<$list>() {
                            return Self::at(list, at).map(|item| item.into_bound(other.py()).into_any());
                        }
                        other.cast::<PyList>().ok()?.get_item(at).ok()
                    }
                }

                #[pymethods]
                impl $list {
                    fn __len__(&self) -> usize {
                        self.items.len()
                    }

                    fn __iter__(slf: &Bound<'_, Self>) -> $iterator {
                        $iterator {
                            list: Some(slf.clone().unbind()),
                            at: 0,
                        }
                    }

                    fn __getitem__<'py>(
                        slf: &Bound<'py, Self>,
                        index: &Bound<'py, PyAny>,
                    ) -> PyResult<Bound<'py, PyAny>> {
                        let py = slf.py();
                        match key(index)? {
                            Key::At(at) => {
                                let list = slf.borrow();
                                let at = position(at, list.items.len())
                                    .ok_or_else(|| PyIndexError::new_err("list index out of range"))?;
                                Ok(list.items[at].bind(py).clone().into_any())
                            }
                            Key::Slice(slice) => {
                                let unpacked = unpacked(&slice)?;
                                // The items, read under a short borrow; the
                                // new list, which Python allocates, made
                                // after it.
                                let items = {
                                    let list = slf.borrow();
                                    picked(adjusted(unpacked, list.items.len()))
                                        .map(|at| list.items[at].clone_ref(py))
                                        .collect::<Vec<_>>()
                                };
                                Ok(PyList::new(py, items)?.into_any())
                            }
                        }
                    }

                    fn __setitem__(
                        slf: &Bound<'_, Self>,
                        index: &Bound<'_, PyAny>,
                        value: &Bound<'_, PyAny>,
                    ) -> PyResult<()> {
                        match key(index)? {
                            Key::At(at) => {
                                let length = slf.borrow().items.len();
                                let at = position(at, length).ok_or_else(|| {
                                    PyIndexError::new_err("list assignment index out of range")
                                })?;
                                let item = Self::item(value)?;
                                // The item replaced is dropped once the list
                                // is no longer borrowed.
                                let _replaced = std::mem::replace(&mut slf.borrow_mut().items[at], item);
                                Ok(())
                            }
                            Key::Slice(slice) => {
                                let unpacked = unpacked(&slice)?;
                                let items =
                                    Self::read(value, Some("must assign iterable to extended slice"))?;
                                let mut list = slf.borrow_mut();
                                let (start, stop, step, count) = adjusted(unpacked, list.items.len());
                                if step == 1 {
                                    let range = clamped(start, stop, list.items.len());
                                    let replaced = list.items.splice(range, items).collect::<Vec<_>>();
                                    drop(list);
                                    drop(replaced);
                                    return Ok(());
                                }
                                if items.len() != count {
                                    return Err(PyValueError::new_err(format!(
                                        "attempt to assign sequence of size {} to extended slice of size {count}",
                                        items.len()
                                    )));
                                }
                                let mut replaced = Vec::with_capacity(count);
                                for (at, item) in picked((start, stop, step, count)).zip(items) {
                                    replaced.push(std::mem::replace(&mut list.items[at], item));
                                }
                                drop(list);
                                drop(replaced);
                                Ok(())
                            }
                        }
                    }

                    fn __delitem__(slf: &Bound<'_, Self>, index: &Bound<'_, PyAny>) -> PyResult<()> {
                        let key = key(index)?;
                        let unpacked = match &key {
                            Key::Slice(slice) => Some(unpacked(slice)?),
                            Key::At(_) => None,
                        };
                        let mut list = slf.borrow_mut();
                        let removed: Vec<Py<$item>> = match (key, unpacked) {
                            (Key::At(at), _) => {
                                let at = position(at, list.items.len()).ok_or_else(|| {
                                    PyIndexError::new_err("list assignment index out of range")
                                })?;
                                vec![list.items.remove(at)]
                            }
                            (Key::Slice(_), Some(unpacked)) => {
                                let adjusted = adjusted(unpacked, list.items.len());
                                if adjusted.2 == 1 {
                                    let range = clamped(adjusted.0, adjusted.1, list.items.len());
                                    list.items.drain(range).collect()
                                } else {
                                    let mut doomed = vec![false; list.items.len()];
                                    for at in picked(adjusted) {
                                        doomed[at] = true;
                                    }
                                    let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut *list.items)
                                        .into_iter()
                                        .zip(doomed)
                                        .partition(|(_, doomed)| *doomed);
                                    *list.items = kept.into_iter().map(|(item, _)| item).collect();
                                    gone.into_iter().map(|(item, _)| item).collect()
                                }
                            }
                            (Key::Slice(_), None) => unreachable!("a slice is unpacked"),
                        };
                        drop(list);
                        drop(removed);
                        Ok(())
                    }

                    fn __contains__(slf: &Bound<'_, Self>, value: &Bound<'_, PyAny>) -> PyResult<bool> {
                        let py = slf.py();
                        let mut at = 0;
                        while let Some(item) = Self::at(slf, at) {
                            if same_or_equal(item.bind(py).as_any(), value)? {
                                return Ok(true);
                            }
                            at += 1;
                        }
                        Ok(false)
                    }

                    fn __eq__<'py>(
                        slf: &Bound<'py, Self>,
                        other: &Bound<'py, PyAny>,
                    ) -> PyResult<Bound<'py, PyAny>> {
                        let py = slf.py();
                        Ok(match Self::equal(slf, other)? {
                            Some(equal) => PyBool::new(py, equal).to_owned().into_any(),
                            None => py.NotImplemented().into_bound(py),
                        })
                    }

                    fn __ne__<'py>(
                        slf: &Bound<'py, Self>,
                        other: &Bound<'py, PyAny>,
                    ) -> PyResult<Bound<'py, PyAny>> {
                        let py = slf.py();
                        Ok(match Self::equal(slf, other)? {
                            Some(equal) => PyBool::new(py, !equal).to_owned().into_any(),
                            None => py.NotImplemented().into_bound(py),
                        })
                    }

                    fn __hash__(&self) -> PyResult<isize> {
                        Err(PyTypeError::new_err(concat!("unhashable type: '", $name, "'")))
                    }

                    /// A list's `repr`, as Python's text: each item read as
                    /// the list stands, its own `repr` called with the list
                    /// unborrowed, and a list met again within its own
                    /// `repr` "[...]" (`Py_ReprEnter`), as a list's is.
                    fn __repr__<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyString>> {
                        let py = slf.py();
                        if slf.borrow().items.is_empty() {
                            return Ok(intern!(py, "[]").clone());
                        }
                        // SAFETY: `slf` is a live object, which
                        // `Py_ReprEnter` marks as within its `repr`, and
                        // which is left on every path below.
                        let entered = unsafe { pyo3::ffi::Py_ReprEnter(slf.as_ptr()) };
                        if entered > 0 {
                            return Ok(intern!(py, "[...]").clone());
                        }
                        if entered < 0 {
                            return Err(PyErr::fetch(py));
                        }
                        let written = Self::written(slf);
                        // SAFETY: as entered above.
                        unsafe { pyo3::ffi::Py_ReprLeave(slf.as_ptr()) };
                        written
                    }

                    /// Appends `item`.
                    fn append(slf: &Bound<'_, Self>, item: Hinted<'_, $item>) -> PyResult<()> {
                        // Checked before the list is borrowed, as its refusal
                        // reads the item's type.
                        let item = Self::item(&item.0)?;
                        slf.borrow_mut().items.push(item);
                        Ok(())
                    }

                    /// Appends each of `items`, read whole and checked first.
                    fn extend(slf: &Bound<'_, Self>, items: Many<'_, $list>) -> PyResult<()> {
                        let items = Self::extending(slf, &items.0)?;
                        slf.borrow_mut().items.extend(items);
                        Ok(())
                    }

                    /// `+=`, as `extend`, in place, as a list's is: PyO3
                    /// gives the list back, which its stub can't say, so
                    /// that ty refuses `+=` of a cell's list, and its callers
                    /// call `extend`.
                    fn __iadd__(slf: &Bound<'_, Self>, items: Many<'_, $list>) -> PyResult<()> {
                        let items = Self::extending(slf, &items.0)?;
                        slf.borrow_mut().items.extend(items);
                        Ok(())
                    }

                    /// Removes the first item that is `value` or equals it.
                    fn remove(slf: &Bound<'_, Self>, value: &Bound<'_, PyAny>) -> PyResult<()> {
                        let py = slf.py();
                        let mut at = 0;
                        while let Some(item) = Self::at(slf, at) {
                            if same_or_equal(item.bind(py).as_any(), value)? {
                                let removed = {
                                    let mut list = slf.borrow_mut();
                                    (at < list.items.len()).then(|| list.items.remove(at))
                                };
                                drop(removed);
                                return Ok(());
                            }
                            at += 1;
                        }
                        Err(PyValueError::new_err("list.remove(x): x not in list"))
                    }

                    /// A copy of the list, each item copied deeply in its
                    /// order, as `copy.deepcopy` copied a list, the copy
                    /// standing for the list in `memo` before any is copied.
                    fn __deepcopy__<'py>(
                        slf: &Bound<'py, Self>,
                        memo: &Bound<'py, PyAny>,
                    ) -> PyResult<Bound<'py, Self>> {
                        let py = slf.py();
                        let deepcopy = DEEPCOPY.import(py, "copy", "deepcopy")?;
                        let copy = Bound::new(py, $list::of(Vec::new()))?;
                        memo.set_item(slf.as_ptr() as usize, &copy)?;
                        let mut at = 0;
                        while let Some(item) = Self::at(slf, at) {
                            let copied = Self::item(&deepcopy.call1((item, memo))?)?;
                            copy.borrow_mut().items.push(copied);
                            at += 1;
                        }
                        Ok(copy)
                    }

                    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
                        for item in self.items.iter() {
                            visit.call(item)?;
                        }
                        Ok(())
                    }

                    /// The collector's clearing of a cycle: the items taken
                    /// out under a short borrow and dropped after it; a list
                    /// borrowed at that moment left as it is, as clearing
                    /// may.
                    fn __clear__(slf: &Bound<'_, Self>) {
                        let _cleared = slf
                            .try_borrow_mut()
                            .map(|mut list| std::mem::take(&mut list.items));
                    }
                }

                #[doc = concat!("An iterator of a cell's ", $kind, ", live, as a list's.")]
                #[pyclass(name = $iterator_name, module = "ledare.layout.cell")]
                pub(super) struct $iterator {
                    /// The list, None once it is exhausted, as a list's
                    /// iterator meets nothing appended after.
                    list: Option<Py<$list>>,
                    at: usize,
                }

                #[pymethods]
                impl $iterator {
                    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
                        slf
                    }

                    /// The next item, StopIteration once there is none, so
                    /// that the stubs type the items as the kind's.
                    fn __next__(slf: &Bound<'_, Self>) -> PyResult<Py<$item>> {
                        let py = slf.py();
                        let (list, at) = {
                            let iterator = slf.borrow();
                            (iterator.list.as_ref().map(|list| list.clone_ref(py)), iterator.at)
                        };
                        let found = list.and_then(|list| $list::at(list.bind(py), at));
                        match found {
                            Some(item) => {
                                slf.borrow_mut().at += 1;
                                super::read_items(1);
                                Ok(item)
                            }
                            None => {
                                // The list let go of once the iterator is
                                // no longer borrowed.
                                let _exhausted = slf.borrow_mut().list.take();
                                Err(pyo3::exceptions::PyStopIteration::new_err(()))
                            }
                        }
                    }

                    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
                        if let Some(list) = &self.list {
                            visit.call(list)?;
                        }
                        Ok(())
                    }

                    /// The collector's clearing of a cycle, as the list's.
                    fn __clear__(slf: &Bound<'_, Self>) {
                        let _cleared = slf
                            .try_borrow_mut()
                            .map(|mut iterator| iterator.list.take());
                    }
                }
            };
        }

        cell_list!(
            PyShapes, PyShapesIterator, PyShape,
            name: "Shapes", iterator: "ShapesIterator",
            field: "a Cell's shapes", kind: "Shapes"
        );
        cell_list!(
            PyInstances, PyInstancesIterator, PyInstance,
            name: "Instances", iterator: "InstancesIterator",
            field: "a Cell's instances", kind: "Instances"
        );
        cell_list!(
            PyPins, PyPinsIterator, PyPin,
            name: "Pins", iterator: "PinsIterator",
            field: "a Cell's pins", kind: "Pins"
        );

        thread_local! {
            /// How many instances' names `Cell.place` has read on this
            /// thread, which a test counts (`indexed_names`): each that its
            /// scan compared, as the Python's did.
            pub(super) static INDEXED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
            /// How many of the names read `Cell.place` has converted to
            /// their text's bytes on this thread, for its list's index,
            /// which a test counts (`converted_names`): each once a scan
            /// found none of the name, and none for a refusal.
            pub(super) static CONVERTED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
        }

        impl PyInstances {
            /// Whether the list's index of its names, where it stands,
            /// holds no instance named `name` (its text's bytes): true only
            /// where the index answers so, which needs no instance read;
            /// false where there is no index standing, or it holds the
            /// name, for `Cell.place` to read the list as the Python did.
            fn lacks_name(list: &Bound<'_, Self>, name: &[u8]) -> bool {
                list.borrow()
                    .items
                    .named()
                    .is_some_and(|named| !named.counts.contains_key(name))
            }

            /// The names `read` of the list's items, as `Cell.place`'s scan
            /// read them, every one of them, made its index, where the list
            /// stands as it stood at `stamp` and no instance has been
            /// renamed since `renamed`.
            fn index(list: &Bound<'_, Self>, stamp: u64, renamed: u64, read: Vec<Vec<u8>>) {
                let mut write = list.borrow_mut();
                if write.items.stamp() != stamp
                    || RENAMED.load(std::sync::atomic::Ordering::SeqCst) != renamed
                {
                    return;
                }
                let mut counts = std::collections::HashMap::with_capacity(read.len());
                for name in read {
                    *counts.entry(name).or_insert(0) += 1;
                }
                // Set beside the items, not through them, which would drop
                // it.
                write.items.named = Some(Named { renamed, counts });
            }

            /// `instance`, named `name` (its text's bytes), appended to
            /// `list`, its index of names kept where it stood.
            fn push_named(list: &Bound<'_, Self>, instance: Py<PyInstance>, name: Vec<u8>) {
                list.borrow_mut().items.push_named(instance, name);
            }

            /// How many names the list's index holds, where it holds one,
            /// standing or not, for a test (`indexed_held`).
            pub(super) fn held(list: &Bound<'_, Self>) -> Option<usize> {
                list.borrow()
                    .items
                    .named
                    .as_ref()
                    .map(|named| named.counts.len())
            }
        }

        /// The shapes of `value` where it is a cell's `Shapes`, as they
        /// stand, for the bindings that take a list or a tuple of shapes:
        /// a cell's list of another kind isn't one.
        pub(super) fn shape_items<'py>(
            value: &Bound<'py, PyAny>,
        ) -> Option<Vec<Bound<'py, PyAny>>> {
            let py = value.py();
            let list = value.cast::<PyShapes>().ok()?;
            let items = list.borrow().snapshot(py);
            super::read_items(items.len());
            Some(
                items
                    .into_iter()
                    .map(|item| item.into_bound(py).into_any())
                    .collect(),
            )
        }

        /// Whether `value` is a cell's `Shapes`, which reads none of it.
        pub(super) fn is_shapes(value: &Bound<'_, PyAny>) -> bool {
            value.cast::<PyShapes>().is_ok()
        }

        /// The shapes of `value`, a cell's `Shapes`, that `keep` keeps,
        /// walked in place under a borrow of the list, each kept one a
        /// clone of its ref: no snapshot of the list, nothing dropped and
        /// none of Python's code called while it is borrowed. Room for a
        /// kept one that can't be made is a MemoryError, as a list's would
        /// be. None where `value` isn't one.
        pub(super) fn shapes_kept(
            value: &Bound<'_, PyAny>,
            mut keep: impl FnMut(&PyShape) -> PyResult<bool>,
        ) -> Option<PyResult<Vec<Py<PyShape>>>> {
            let py = value.py();
            let list = value.cast::<PyShapes>().ok()?;
            // Declared before the borrow, so that the refs cloned outlive
            // it, and are dropped, on any path, once it is let go of.
            let mut kept: Vec<KeptRef> = Vec::new();
            let mut stopped: Option<PyErr> = None;
            let mut no_room = false;
            let walking = Walking::of(list);
            for item in walking.0.items.iter() {
                super::read_items(1);
                match keep(item.get()) {
                    Ok(false) => {}
                    Ok(true) => {
                        if kept.try_reserve(1).is_err() {
                            no_room = true;
                            break;
                        }
                        kept.push(KeptRef(Some(item.clone_ref(py))));
                    }
                    Err(error) => {
                        stopped = Some(error);
                        break;
                    }
                }
            }
            drop(walking);
            if no_room {
                return Some(Err(pyo3::exceptions::PyMemoryError::new_err(())));
            }
            Some(match stopped {
                Some(error) => Err(error),
                None => Ok(kept.into_iter().filter_map(KeptRef::into_inner).collect()),
            })
        }

        thread_local! {
            /// Whether a cell's list is borrowed for a walk (`Walking`), and
            /// how many refs that a walk kept were dropped while it was
            /// (`KeptRef`), which a test counts: none should be
            /// (`walked_drops`).
            static WALKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
            pub(super) static WALKED_DROPS: std::cell::Cell<u64> =
                const { std::cell::Cell::new(0) };
        }

        /// A borrow of a cell's `Shapes` for a walk, which marks the thread
        /// as walking while it is held.
        struct Walking<'py>(PyRef<'py, PyShapes>);

        impl<'py> Walking<'py> {
            fn of(list: &Bound<'py, PyShapes>) -> Walking<'py> {
                WALKING.with(|walking| walking.set(true));
                Walking(list.borrow())
            }
        }

        impl Drop for Walking<'_> {
            fn drop(&mut self) {
                WALKING.with(|walking| walking.set(false));
            }
        }

        /// A ref that a walk kept, which counts its drop where the thread
        /// is still walking (`WALKED_DROPS`).
        struct KeptRef(Option<Py<PyShape>>);

        impl KeptRef {
            fn into_inner(mut self) -> Option<Py<PyShape>> {
                self.0.take()
            }
        }

        impl Drop for KeptRef {
            fn drop(&mut self) {
                if self.0.is_some() && WALKING.with(std::cell::Cell::get) {
                    WALKED_DROPS.with(|drops| drops.set(drops.get() + 1));
                }
            }
        }

        /// The pins of `value` where it is a cell's `Pins`, as they stand,
        /// for the bindings that take a list or a tuple of pins: a cell's
        /// list of another kind isn't one.
        pub(super) fn pin_items<'py>(value: &Bound<'py, PyAny>) -> Option<Vec<Bound<'py, PyAny>>> {
            let py = value.py();
            let list = value.cast::<PyPins>().ok()?;
            let items = list.borrow().snapshot(py);
            Some(
                items
                    .into_iter()
                    .map(|item| item.into_bound(py).into_any())
                    .collect(),
            )
        }

        /// The refusal of a cell's pickle or shallow copy, which names what
        /// copies it instead.
        fn refused_copy() -> PyErr {
            PyTypeError::new_err(
                "a Cell can't be pickled or copied shallowly: copy it whole with copy.deepcopy, \
                 or carry it as its message (Cell.proto, Cell.library)",
            )
        }

        /// A cell's geometry, of which cell.py's `Cell` is made: its name, a
        /// str; whether it is finished, after which `add`, `place` and `pin`
        /// refuse; and its shapes, instances and pins, each a list of its
        /// kind (`cell_list`), which the cell holds as it held a list. Its
        /// records are its Python's, in its `__dict__`. It is copied deeply
        /// as `copy.deepcopy` copied the Python's object, made by its class's
        /// `__new__`, the copy standing for it in the memo before its fields
        /// are copied, in their order: shapes, instances, pins, then its
        /// records, then whether it is finished.
        #[pyclass(subclass, name = "CellBase", module = "ledare.layout._core")]
        pub(super) struct PyCellBase {
            name: Py<PyString>,
            shapes: Py<PyShapes>,
            instances: Py<PyInstances>,
            pins: Py<PyPins>,
            frozen: bool,
        }

        /// A cell's message's parts, read once each: its name, and its
        /// drawing with its records' bytes or its GDS, each str as its text.
        struct Encoded {
            name: String,
            body: Body,
        }

        enum Body {
            Drawn {
                shapes: Vec<(String, String, geometry::Rect, i32, bool, String)>,
                placements: Vec<(String, String, geometry::Transform)>,
                pins: Vec<(String, String, geometry::Rect, String)>,
                records: Vec<u8>,
            },
            Elsewhere {
                gds: Vec<u8>,
                in_gds: String,
                pins: Vec<(String, String, geometry::Rect, String)>,
            },
        }

        fn model_rect(rect: &geometry::Rect) -> cell_library::Rect {
            cell_library::Rect {
                x0: rect.x0,
                y0: rect.y0,
                x1: rect.x1,
                y1: rect.y1,
            }
        }

        impl Encoded {
            fn pins(
                pins: &[(String, String, geometry::Rect, String)],
            ) -> Vec<cell_library::Pin<'_>> {
                pins.iter()
                    .map(|(net, layer, rect, scope)| cell_library::Pin {
                        net,
                        layer,
                        rect: model_rect(rect),
                        scope,
                    })
                    .collect()
            }

            /// The cell's shapes, each with its source or, where `sources`
            /// is given, the library's merged source of it.
            fn shapes(
                &self,
                sources: Option<&cell_library::Sources>,
            ) -> Vec<cell_library::Shape<'_>> {
                let Body::Drawn { shapes, .. } = &self.body else {
                    return Vec::new();
                };
                shapes
                    .iter()
                    .map(|(layer, net, rect, source, relaxed_strip, scope)| {
                        let shape = cell_library::Shape {
                            layer,
                            net,
                            rect: model_rect(rect),
                            source: *source,
                            relaxed_strip: *relaxed_strip,
                            scope,
                        };
                        let merged = sources.and_then(|sources| sources.merged(&self.name, &shape));
                        cell_library::Shape {
                            source: merged.unwrap_or(shape.source),
                            ..shape
                        }
                    })
                    .collect()
            }

            /// The cell's message (`cell_library::cell`, `external`), its
            /// shapes' sources the library's where `sources` is given.
            fn message(&self, sources: Option<&cell_library::Sources>) -> Vec<u8> {
                match &self.body {
                    Body::Drawn {
                        placements,
                        pins,
                        records,
                        ..
                    } => {
                        let placements: Vec<_> = placements
                            .iter()
                            .map(|(name, cell, t)| cell_library::Placement {
                                name,
                                cell,
                                x: t.x,
                                y: t.y,
                                rotation: t.rotation,
                                mirror: t.mirror,
                            })
                            .collect();
                        let drawn = cell_library::drawn(
                            &self.shapes(sources),
                            &placements,
                            &Self::pins(pins),
                        );
                        cell_library::cell(&self.name, &drawn, records)
                    }
                    Body::Elsewhere { gds, in_gds, pins } => {
                        cell_library::external(&self.name, gds, in_gds, &Self::pins(pins))
                    }
                }
            }
        }

        /// A str's text, as protobuf's serializer reads it: a lone
        /// surrogate a UnicodeEncodeError.
        fn text(value: &Py<PyString>, py: Python<'_>) -> PyResult<String> {
            Ok(value.bind(py).to_str()?.to_owned())
        }

        /// The cell's message's parts (`Encoded`), read as cell.py's
        /// `proto` read them, in its order: its name, its pins, whether it
        /// is drawn elsewhere (its `external`, None or exactly a tuple of
        /// bytes and a str), its shapes, its placements and its records,
        /// which its `_records` writes. Each of its fields is read under a
        /// short borrow, and its strs read after.
        fn encoded(cell: &Bound<'_, PyCellBase>) -> PyResult<Encoded> {
            let py = cell.py();
            let (name, shapes, instances, pins) = {
                let base = cell.borrow();
                (
                    base.name.clone_ref(py),
                    base.shapes.clone_ref(py),
                    base.instances.clone_ref(py),
                    base.pins.clone_ref(py),
                )
            };
            let name = text(&name, py)?;
            let pins = {
                let held = pins.bind(py).borrow().snapshot(py);
                let mut read = Vec::with_capacity(held.len());
                for pin in held {
                    let pin = pin.get();
                    read.push((
                        text(&pin.net, py)?,
                        text(&pin.layer, py)?,
                        pin.rect.get().rect,
                        text(&pin.scope, py)?,
                    ));
                }
                read
            };
            let external = cell.getattr(intern!(py, "external"))?;
            if !external.is_none() {
                let refused = || -> PyResult<PyErr> {
                    Ok(PyTypeError::new_err(format!(
                        "a Cell's external must be None or a tuple of bytes and a str, not {}",
                        type_name(&external)?
                    )))
                };
                let Ok(pair) = external.cast::<PyTuple>() else {
                    return Err(refused()?);
                };
                if !pair.is_exact_instance_of::<PyTuple>() || pair.len() != 2 {
                    return Err(refused()?);
                }
                let (gds, in_gds) = (pair.get_item(0)?, pair.get_item(1)?);
                if !gds.is_exact_instance_of::<pyo3::types::PyBytes>()
                    || !in_gds.is_exact_instance_of::<PyString>()
                {
                    return Err(refused()?);
                }
                return Ok(Encoded {
                    name,
                    body: Body::Elsewhere {
                        gds: gds.cast::<pyo3::types::PyBytes>()?.as_bytes().to_vec(),
                        in_gds: in_gds.cast::<PyString>()?.to_str()?.to_owned(),
                        pins,
                    },
                });
            }
            let mut read_shapes = Vec::new();
            let held = shapes.bind(py).borrow().snapshot(py);
            for shape in held {
                let shape = shape.get();
                read_shapes.push((
                    text(&shape.layer, py)?,
                    text(&shape.net, py)?,
                    shape.rect.get().rect,
                    shape.source,
                    shape.relaxed_strip,
                    text(&shape.scope, py)?,
                ));
            }
            let mut placements = Vec::new();
            let held = instances.bind(py).borrow().snapshot(py);
            for instance in held {
                let (named, transform, placed) = {
                    let instance = instance.bind(py).borrow();
                    (
                        instance.name.clone_ref(py),
                        instance.transform.get().transform,
                        PyInstance::uncleared(&instance.cell, py)?,
                    )
                };
                let placed = placed
                    .bind(py)
                    .cast::<PyCellBase>()?
                    .borrow()
                    .name
                    .clone_ref(py);
                placements.push((text(&named, py)?, text(&placed, py)?, transform));
            }
            let records = cell.call_method0(intern!(py, "_records"))?;
            let Ok(records) = records.cast::<pyo3::types::PyBytes>() else {
                return Err(PyTypeError::new_err(format!(
                    "a Cell's records must be bytes, not {}",
                    type_name(&records)?
                )));
            };
            Ok(Encoded {
                name,
                body: Body::Drawn {
                    shapes: read_shapes,
                    placements,
                    pins,
                    records: records.as_bytes().to_vec(),
                },
            })
        }

        /// A cell on a walk of bounding boxes (`PyCellBase::bounding`).
        struct Bounding<'py> {
            cell: Bound<'py, PyCellBase>,
            name: Py<PyString>,
            rects: Vec<geometry::Rect>,
            placed: Vec<(Bound<'py, PyCellBase>, Py<PyTransform>)>,
            next: usize,
        }

        /// A cell on a fingerprint's walk: its message, the cells that it
        /// places, in their instances' names' order, and how many of them the
        /// walk has met.
        struct Frame<'py> {
            cell: Bound<'py, PyCellBase>,
            message: Vec<u8>,
            children: Vec<Bound<'py, PyCellBase>>,
            next: usize,
        }

        /// A rectangle of a library's, made as `Rect.of` made it: one of no
        /// area is `Rect`'s ValueError.
        fn read_rect(py: Python<'_>, rect: &cell_library::Rect) -> PyResult<Py<PyRect>> {
            let found = geometry::Rect::checked(rect.x0, rect.y0, rect.x1, rect.y1)
                .map_err(super::emptied)?;
            Py::new(py, PyRect::value(py, found)?)
        }

        fn read_pins(py: Python<'_>, pins: &[cell_library::Pin<'_>]) -> PyResult<Vec<Py<PyPin>>> {
            pins.iter()
                .map(|pin| {
                    Py::new(
                        py,
                        PyPin {
                            net: PyString::new(py, pin.net).unbind(),
                            layer: PyString::new(py, pin.layer).unbind(),
                            rect: read_rect(py, &pin.rect)?,
                            scope: PyString::new(py, pin.scope).unbind(),
                        },
                    )
                })
                .collect()
        }

        /// The making of a library's cells (`cells_from_library`): the
        /// library, each cell's message by its name, the last of a name,
        /// with its place among the library's cells, and the cells made,
        /// each once, by name.
        struct Making<'a, 'py> {
            py: Python<'py>,
            class: Bound<'py, PyType>,
            library: Bound<'py, PyAny>,
            messages: std::collections::HashMap<&'a str, (usize, &'a cell_library::CellRead<'a>)>,
            made: std::collections::HashMap<&'a str, Bound<'py, PyAny>>,
        }

        /// A cell that a library's making has begun: its name, its place
        /// among the library's cells, the cell, its pins, and, of one drawn
        /// here, its placements, the names of those placed and how many;
        /// of one drawn elsewhere, its GDS and the cell in it.
        struct Begun<'a, 'py> {
            name: &'a str,
            at: usize,
            cell: Bound<'py, PyAny>,
            base: Bound<'py, PyCellBase>,
            pins: Vec<Py<PyPin>>,
            placements: &'a [cell_library::Placement<'a>],
            named: cell_library::Names<&'a str>,
            next: usize,
            elsewhere: Option<(&'a [u8], &'a str)>,
        }

        impl<'a, 'py> Making<'a, 'py> {
            /// The cell named `top`, with the cells it places, each made
            /// once, as cell.py's `from_library` made them, by a walk of a
            /// stack of its own, so that a library of any depth is read
            /// within the Rust's stack: each cell begun (`begin`), then each
            /// cell that it places made before it is placed, in its
            /// placements' order, then the cell finished; a cell met again on
            /// the walk's own path, cells that place each other, a
            /// RecursionError, as the Python's recursion raised.
            fn make(&mut self, top: &'a str) -> PyResult<Bound<'py, PyAny>> {
                if let Some(found) = self.made.get(top) {
                    return Ok(found.clone());
                }
                let mut active = std::collections::HashSet::from([top]);
                let mut stack = vec![self.begin(top)?];
                while let Some(frame) = stack.last_mut() {
                    if let Some(placement) = frame.placements.get(frame.next) {
                        if let Some(placed) = self.made.get(placement.cell) {
                            let placed = placed.clone();
                            place(&frame.base, placement, placed, &mut frame.named)?;
                            frame.next += 1;
                            continue;
                        }
                        if !active.insert(placement.cell) {
                            return Err(pyo3::exceptions::PyRecursionError::new_err(
                                "maximum recursion depth exceeded",
                            ));
                        }
                        let begun = self.begin(placement.cell)?;
                        stack.push(begun);
                        continue;
                    }
                    let Some(mut frame) = stack.pop() else { break };
                    self.finish(&mut frame)?;
                    active.remove(frame.name);
                    self.made.insert(frame.name, frame.cell);
                }
                Ok(self.made[top].clone())
            }

            /// A cell begun of its message, as cell.py's `from_library`
            /// began it, in its order: its pins read, then the cell,
            /// `Cell(name)`, and, of one drawn here, its shapes.
            fn begin(&mut self, name: &'a str) -> PyResult<Begun<'a, 'py>> {
                let py = self.py;
                let Some((at, message)) = self.messages.get(name).copied() else {
                    return Err(cell_error(
                        py,
                        intern!(py, "the library has no cell {}"),
                        (name,),
                    ));
                };
                let pins = match &message.body {
                    cell_library::BodyRead::Drawn { pins, .. }
                    | cell_library::BodyRead::Elsewhere { pins, .. } => read_pins(py, pins)?,
                };
                let cell = self.class.call1((name,))?;
                let base = cell.cast::<PyCellBase>()?.clone();
                let (placements, elsewhere): (&'a [cell_library::Placement<'a>], _) =
                    match &message.body {
                        cell_library::BodyRead::Elsewhere { gds, in_gds, .. } => {
                            (&[], Some((*gds, *in_gds)))
                        }
                        cell_library::BodyRead::Drawn {
                            shapes, placements, ..
                        } => {
                            let mut drawn = Vec::with_capacity(shapes.len());
                            for shape in shapes {
                                drawn.push(Py::new(
                                    py,
                                    PyShape {
                                        layer: PyString::new(py, shape.layer).unbind(),
                                        rect: read_rect(py, &shape.rect)?,
                                        net: PyString::new(py, shape.net).unbind(),
                                        source: shape.source,
                                        relaxed_strip: shape.relaxed_strip,
                                        scope: PyString::new(py, shape.scope).unbind(),
                                    },
                                )?);
                            }
                            let held = base.borrow().shapes.clone_ref(py);
                            held.bind(py).borrow_mut().items.extend(drawn);
                            (placements.as_slice(), None)
                        }
                    };
                Ok(Begun {
                    name,
                    at,
                    cell,
                    base,
                    pins,
                    placements,
                    named: cell_library::Names::default(),
                    next: 0,
                    elsewhere,
                })
            }

            /// A begun cell finished, as cell.py's `from_library` finished
            /// it: of one drawn here, its records, read by `_read_records`
            /// of its message's geometry as the library holds it, which
            /// protobuf has parsed, as the Python read them, its pins, and
            /// finished; of one drawn elsewhere, as `Cell.from_gds` made it,
            /// its pins, finished, and its GDS.
            fn finish(&mut self, begun: &mut Begun<'a, 'py>) -> PyResult<()> {
                let py = self.py;
                let pins = std::mem::take(&mut begun.pins);
                match begun.elsewhere {
                    Some((gds, in_gds)) => {
                        finish(&begun.base, pins)?;
                        let external = (
                            pyo3::types::PyBytes::new(py, gds),
                            PyString::new(py, in_gds),
                        );
                        begun.cell.setattr(intern!(py, "external"), external)?;
                    }
                    None => {
                        let geometry = self
                            .library
                            .getattr(intern!(py, "cells"))?
                            .get_item(begun.at)?
                            .getattr(intern!(py, "geometry"))?;
                        begun
                            .cell
                            .call_method1(intern!(py, "_read_records"), (geometry,))?;
                        finish(&begun.base, pins)?;
                    }
                }
                Ok(())
            }
        }

        /// `placed`, a made cell, placed in `base`, a cell being made, as
        /// `placement` places it, as cell.py's `from_library` placed it: as
        /// `Cell.place` places a finished cell in an open one, refusing a
        /// name that the cell has placed already (`named`, by its hash, not
        /// by `Cell.place`'s reading of every instance before it), then its
        /// transform made of the placement's, as `Transform` makes one.
        fn place<'a>(
            base: &Bound<'_, PyCellBase>,
            placement: &cell_library::Placement<'a>,
            placed: Bound<'_, PyAny>,
            named: &mut cell_library::Names<&'a str>,
        ) -> PyResult<()> {
            let py = base.py();
            let name = PyString::new(py, placement.name).unbind();
            if !named.place(placement.name) {
                let own = base.borrow().name.clone_ref(py);
                return Err(cell_error(
                    py,
                    intern!(py, "{} already has an instance {}"),
                    (own, name),
                ));
            }
            let transform = Py::new(
                py,
                PyTransform::new(
                    placement.x,
                    placement.y,
                    i64::from(placement.rotation),
                    placement.mirror,
                )?,
            )?;
            let instance = Py::new(
                py,
                PyInstance {
                    name,
                    transform,
                    cell: Some(placed.unbind()),
                    parent: Some(base.clone().into_any().unbind()),
                },
            )?;
            let instances = base.borrow().instances.clone_ref(py);
            instances.bind(py).borrow_mut().items.push(instance);
            Ok(())
        }

        /// A made cell's pins, set, and the cell finished.
        fn finish(base: &Bound<'_, PyCellBase>, pins: Vec<Py<PyPin>>) -> PyResult<()> {
            let pins = Py::new(base.py(), PyPins::of(pins))?;
            let _replaced = {
                let mut cell = base.borrow_mut();
                cell.frozen = true;
                std::mem::replace(&mut cell.pins, pins)
            };
            Ok(())
        }

        /// The top cell of `library`, exactly cell.proto's `Library`, with
        /// the cells it places, as cell.py's `Cell`s, each made once, as
        /// cell.py's `from_library` made them: their drawings read from its
        /// message's bytes (`cell_library::read_library`), their records by
        /// cell.py's `_read_records` of the message as protobuf parsed it.
        #[pyfunction]
        pub(super) fn cells_from_library(library: &Bound<'_, PyAny>) -> PyResult<CellObject> {
            let py = library.py();
            let libraries = LIBRARY.import(py, "ledare.layout.cell_pb2", "Library")?;
            let library = exactly(library.clone(), libraries, "library", "a Library")?;
            let written = library.call_method0(intern!(py, "SerializeToString"))?;
            let written = written.cast::<pyo3::types::PyBytes>()?;
            let mut bodies = Vec::new();
            let read = cell_library::read_library(written.as_bytes(), &mut bodies)
                .map_err(|_| PyValueError::new_err("a library's message is malformed"))?;
            let mut making = Making {
                py,
                class: CELL.import(py, "ledare.layout.cell", "Cell")?.clone(),
                library: library.clone(),
                messages: read
                    .cells
                    .iter()
                    .enumerate()
                    .map(|(at, cell)| (cell.name, (at, cell)))
                    .collect(),
                made: std::collections::HashMap::new(),
            };
            Ok(CellObject(making.make(read.top)?.unbind()))
        }

        /// The cells that a walk of a hierarchy has read, by their objects'
        /// addresses, held while the walk lasts, so that no other object
        /// takes an address: each one's message's parts and fingerprint.
        #[derive(Default)]
        struct Walked<'py> {
            held: Vec<Bound<'py, PyAny>>,
            encoded: std::collections::HashMap<usize, std::rc::Rc<Encoded>>,
            fingerprints: std::collections::HashMap<usize, String>,
        }

        impl<'py> Walked<'py> {
            fn encoded(&mut self, cell: &Bound<'py, PyCellBase>) -> PyResult<std::rc::Rc<Encoded>> {
                let at = cell.as_ptr() as usize;
                if let Some(found) = self.encoded.get(&at) {
                    return Ok(found.clone());
                }
                let found = std::rc::Rc::new(encoded(cell)?);
                self.held.push(cell.clone().into_any());
                self.encoded.insert(at, found.clone());
                Ok(found)
            }

            /// The cell's message and the cells that it places, in their
            /// instances' names' order (Python's sort of the names, stable,
            /// which UTF-8's bytes' order is), as its fingerprint reads them.
            fn frame(&mut self, cell: &Bound<'py, PyCellBase>) -> PyResult<Frame<'py>> {
                let py = cell.py();
                let message = self.encoded(cell)?.message(None);
                let mut placed = Vec::new();
                let held = cell.borrow().placed(py);
                for instance in held {
                    let (name, child) = {
                        let instance = instance.bind(py).borrow();
                        (
                            instance.name.clone_ref(py),
                            PyInstance::uncleared(&instance.cell, py)?,
                        )
                    };
                    placed.push((text(&name, py)?, child.into_bound(py)));
                }
                placed.sort_by(|a, b| a.0.cmp(&b.0));
                let children = placed
                    .into_iter()
                    .map(|(_, child)| Ok(child.cast_into::<PyCellBase>()?))
                    .collect::<PyResult<Vec<_>>>()?;
                Ok(Frame {
                    cell: cell.clone(),
                    message,
                    children,
                    next: 0,
                })
            }

            /// cell.py's fingerprint of `top` (`cell_library::fingerprint`),
            /// of its message and its placed cells' fingerprints, in its
            /// instances' names' order, each found once a walk: a walk of a
            /// stack of its own, so that a hierarchy of any depth is walked
            /// within the Rust's stack, each cell read when the Python's
            /// recursion read it; a cell met again on the walk's own path,
            /// cells that place themselves, a RecursionError, as that
            /// recursion raised.
            fn fingerprint(&mut self, top: &Bound<'py, PyCellBase>) -> PyResult<String> {
                let at = |cell: &Bound<'py, PyCellBase>| cell.as_ptr() as usize;
                if let Some(found) = self.fingerprints.get(&at(top)) {
                    return Ok(found.clone());
                }
                let mut active = std::collections::HashSet::from([at(top)]);
                let mut stack = vec![self.frame(top)?];
                while let Some(frame) = stack.last_mut() {
                    if frame.next < frame.children.len() {
                        let child = frame.children[frame.next].clone();
                        frame.next += 1;
                        if self.fingerprints.contains_key(&at(&child)) {
                            continue;
                        }
                        if !active.insert(at(&child)) {
                            return Err(pyo3::exceptions::PyRecursionError::new_err(
                                "maximum recursion depth exceeded",
                            ));
                        }
                        let child = self.frame(&child)?;
                        stack.push(child);
                        continue;
                    }
                    let Some(frame) = stack.pop() else { break };
                    let children = frame
                        .children
                        .iter()
                        .map(|child| self.fingerprints[&at(child)].as_str())
                        .collect::<Vec<_>>();
                    let found = cell_library::fingerprint(&frame.message, &children)
                        .map_err(|_| PyValueError::new_err("a cell's message is malformed"))?;
                    active.remove(&at(&frame.cell));
                    self.fingerprints.insert(at(&frame.cell), found);
                }
                Ok(self.fingerprints[&at(top)].clone())
            }

            /// cell.py's `cells`: `top` and every cell below it, by name, in
            /// the order that a walk of its instances meets them, a cell of
            /// a name met again by its object or as a cell of the same
            /// fingerprint, which is the same cell, and not walked again; of
            /// another fingerprint, a CellError.
            fn cells(
                &mut self,
                top: &Bound<'py, PyCellBase>,
            ) -> PyResult<Vec<(Py<PyString>, Bound<'py, PyCellBase>)>> {
                let py = top.py();
                let mut found: Vec<(Py<PyString>, Bound<'py, PyCellBase>)> = Vec::new();
                // The cells found by their names, the exact strs that they
                // hold, as Python's dict keyed them, which a str of any
                // text, a lone surrogate's too, keys: their places in
                // `found`.
                let by_name = PyDict::new(py);
                let mut stack = vec![top.clone()];
                while let Some(cell) = stack.pop() {
                    let name = cell.borrow().name.clone_ref(py);
                    if let Some(known) = by_name.get_item(&name)? {
                        let known = found[known.extract::<usize>()?].1.clone();
                        if !known.is(&cell)
                            && self.fingerprint(&known)? != self.fingerprint(&cell)?
                        {
                            return Err(cell_error(
                                py,
                                intern!(py, "two different cells are named {}"),
                                (name,),
                            ));
                        }
                        continue;
                    }
                    by_name.set_item(&name, found.len())?;
                    found.push((name, cell.clone()));
                    let mut children = Vec::new();
                    let held = cell.borrow().placed(py);
                    for instance in held {
                        let child = PyInstance::uncleared(&instance.bind(py).borrow().cell, py)?;
                        children.push(child.into_bound(py).cast_into::<PyCellBase>()?);
                    }
                    // Depth first, in the instances' order.
                    stack.extend(children.into_iter().rev());
                }
                Ok(found)
            }
        }

        impl PyCellBase {
            /// The cell's `CellError` where it is finished.
            pub(super) fn check_open(slf: &Bound<'_, Self>) -> PyResult<()> {
                let py = slf.py();
                let (frozen, name) = {
                    let cell = slf.borrow();
                    (cell.frozen, cell.name.clone_ref(py))
                };
                if frozen {
                    return Err(cell_error(
                        py,
                        intern!(py, "{} is finished and can't change"),
                        (name,),
                    ));
                }
                Ok(())
            }

            /// The bounding box of the cell's shapes, pins and instances,
            /// each instance's as it places its cell's; a `CellError` where
            /// it has none, and a RecursionError where its cells place
            /// themselves, as the Python's recursion raised: a walk of a
            /// stack of its own, so that a hierarchy of any depth is walked
            /// within the Rust's stack, each cell read in the Python's
            /// order, the instances' in theirs.
            pub(super) fn bounds(top: &Bound<'_, Self>) -> PyResult<geometry::Rect> {
                let at = |cell: &Bound<'_, PyCellBase>| cell.as_ptr() as usize;
                let mut found: std::collections::HashMap<usize, geometry::Rect> =
                    std::collections::HashMap::new();
                let mut active = std::collections::HashSet::from([at(top)]);
                let mut stack = vec![Self::bounding(top)?];
                while let Some(frame) = stack.last_mut() {
                    if let Some((placed, transform)) = frame.placed.get(frame.next) {
                        let placed = placed.clone();
                        let transform = transform.get().transform;
                        if let Some(bounds) = found.get(&at(&placed)) {
                            let moved = transform.checked_rect(bounds).ok_or_else(past_64_bits)?;
                            frame.rects.push(moved);
                            frame.next += 1;
                            continue;
                        }
                        if !active.insert(at(&placed)) {
                            return Err(pyo3::exceptions::PyRecursionError::new_err(
                                "maximum recursion depth exceeded",
                            ));
                        }
                        let child = Self::bounding(&placed)?;
                        stack.push(child);
                        continue;
                    }
                    let Some(frame) = stack.pop() else { break };
                    let py = frame.cell.py();
                    let bounds = geometry::Rect::bounding(frame.rects)
                        .ok_or_else(|| cell_error(py, intern!(py, "{} is empty"), (frame.name,)))?;
                    active.remove(&at(&frame.cell));
                    found.insert(at(&frame.cell), bounds);
                }
                Ok(found[&at(top)])
            }

            /// A cell on a walk of bounding boxes: its shapes' and pins'
            /// rectangles, the cells that it places, each with its
            /// instance's transform, and how many of them the walk has put.
            fn bounding<'py>(cell: &Bound<'py, Self>) -> PyResult<Bounding<'py>> {
                let py = cell.py();
                let (name, shapes, pins, instances) = {
                    let base = cell.borrow();
                    (
                        base.name.clone_ref(py),
                        base.shapes.clone_ref(py),
                        base.pins.clone_ref(py),
                        base.instances.clone_ref(py),
                    )
                };
                let mut rects: Vec<geometry::Rect> = shapes
                    .bind(py)
                    .borrow()
                    .items
                    .iter()
                    .map(|shape| shape.get().rect.get().rect)
                    .collect();
                rects.extend(
                    pins.bind(py)
                        .borrow()
                        .items
                        .iter()
                        .map(|pin| pin.get().rect.get().rect),
                );
                let held = instances.bind(py).borrow().snapshot(py);
                let mut placed = Vec::with_capacity(held.len());
                for instance in held {
                    let (child, transform) = {
                        let instance = instance.bind(py).borrow();
                        (
                            PyInstance::uncleared(&instance.cell, py)?,
                            instance.transform.clone_ref(py),
                        )
                    };
                    placed.push((child.into_bound(py).cast_into::<PyCellBase>()?, transform));
                }
                Ok(Bounding {
                    cell: cell.clone(),
                    name,
                    rects,
                    placed,
                    next: 0,
                })
            }

            /// The cell's name.
            pub(super) fn named(&self, py: Python<'_>) -> Py<PyString> {
                self.name.clone_ref(py)
            }

            /// The cell's shapes, as they stand.
            pub(super) fn drawn(&self, py: Python<'_>) -> Vec<Py<PyShape>> {
                self.shapes.bind(py).borrow().snapshot(py)
            }

            /// The cell's instances, as they stand.
            pub(super) fn placed(&self, py: Python<'_>) -> Vec<Py<PyInstance>> {
                self.instances.bind(py).borrow().snapshot(py)
            }

            /// The cell's pins, as they stand.
            fn pinned(&self, py: Python<'_>) -> Vec<Py<PyPin>> {
                self.pins.bind(py).borrow().snapshot(py)
            }
        }

        /// A cell's object's address, which tells it apart while it is held.
        fn at(cell: &Bound<'_, PyCellBase>) -> usize {
            cell.as_ptr() as usize
        }

        /// A walk of Python's cells (`cell_flat::Tree`), of a kind of
        /// path: how its path is made of the path of the cell placing it
        /// and the instance's name, of Python's strs, each as the Python
        /// made it.
        trait Joining:
            cell_flat::Tree<
                Cell = Py<PyCellBase>,
                Shapes = Py<PyShapes>,
                Instances = Py<PyInstances>,
            >
        {
            fn joined(
                py: Python<'_>,
                path: &Self::Path,
                name: Py<PyString>,
            ) -> PyResult<Self::Path>;
            fn traverse(path: &Self::Path, visit: &PyVisit<'_>) -> Result<(), PyTraverseError>;
        }

        /// A walk of shapes (`Cell.flat`), whose frames each hold the name
        /// of the instance that placed its cell, None at the top: a shape's
        /// path, which the Python made from the bottom up, `f"{name}/{path}"
        /// if path else name` at each level, is made of them when its frame
        /// gives its first shape (`PyFlat::path_of`), so that a frame that
        /// gives none makes none.
        enum ShapePaths {}

        impl cell_flat::Tree for ShapePaths {
            type Cell = Py<PyCellBase>;
            type Path = Option<Py<PyString>>;
            type Shapes = Py<PyShapes>;
            type Instances = Py<PyInstances>;
        }

        impl Joining for ShapePaths {
            fn joined(
                _py: Python<'_>,
                _path: &Option<Py<PyString>>,
                name: Py<PyString>,
            ) -> PyResult<Option<Py<PyString>>> {
                Ok(Some(name))
            }

            fn traverse(
                path: &Option<Py<PyString>>,
                visit: &PyVisit<'_>,
            ) -> Result<(), PyTraverseError> {
                if let Some(name) = path {
                    visit.call(name)?;
                }
                Ok(())
            }
        }

        /// A walk of cells (`Cell.walk`), whose cell's path the Python made
        /// from the top down, `f"{path}/{name}" if path else name`.
        enum CellPaths {}

        impl cell_flat::Tree for CellPaths {
            type Cell = Py<PyCellBase>;
            type Path = Py<PyString>;
            type Shapes = Py<PyShapes>;
            type Instances = Py<PyInstances>;
        }

        impl Joining for CellPaths {
            fn joined(
                py: Python<'_>,
                path: &Py<PyString>,
                name: Py<PyString>,
            ) -> PyResult<Py<PyString>> {
                if path.bind(py).is_empty()? {
                    return Ok(name);
                }
                Ok(path
                    .bind(py)
                    .add("/")?
                    .add(name.bind(py))?
                    .cast_into::<PyString>()?
                    .unbind())
            }

            fn traverse(path: &Py<PyString>, visit: &PyVisit<'_>) -> Result<(), PyTraverseError> {
                visit.call(path)
            }
        }

        /// How a walk reads Python's cells (`cell_flat::Reader`): each list
        /// as the cell holds it when the walk takes it, each item as the
        /// list stands, under short borrows, and the paths made after.
        struct Reading<'py>(Python<'py>);

        impl<J: Joining> cell_flat::Reader<J> for Reading<'_> {
            type Shape = Py<PyShape>;
            type Name = Py<PyString>;
            type Error = PyErr;

            fn key(&self, cell: &Py<PyCellBase>) -> usize {
                cell.as_ptr() as usize
            }

            fn shapes(&mut self, cell: &Py<PyCellBase>) -> PyResult<Py<PyShapes>> {
                Ok(cell.bind(self.0).borrow().shapes.clone_ref(self.0))
            }

            fn shape(&mut self, shapes: &Py<PyShapes>, at: usize) -> Option<Py<PyShape>> {
                PyShapes::at(shapes.bind(self.0), at)
            }

            fn instances(&mut self, cell: &Py<PyCellBase>) -> PyResult<Py<PyInstances>> {
                Ok(cell.bind(self.0).borrow().instances.clone_ref(self.0))
            }

            fn instance(
                &mut self,
                instances: &Py<PyInstances>,
                at: usize,
            ) -> PyResult<Option<(Py<PyString>, Py<PyCellBase>, geometry::Transform)>> {
                let py = self.0;
                let Some(instance) = PyInstances::at(instances.bind(py), at) else {
                    return Ok(None);
                };
                let (name, cell, transform) = {
                    let instance = instance.bind(py).borrow();
                    (
                        instance.name.clone_ref(py),
                        PyInstance::uncleared(&instance.cell, py)?,
                        instance.transform.get().transform,
                    )
                };
                let cell = cell.into_bound(py).cast_into::<PyCellBase>()?.unbind();
                Ok(Some((name, cell, transform)))
            }

            fn path(&mut self, path: &J::Path, name: Py<PyString>) -> PyResult<J::Path> {
                J::joined(self.0, path, name)
            }
        }

        /// A walk's stop as Python's error: cells that place each other
        /// the RecursionError that the Python's recursion raised.
        fn stopped(stop: cell_flat::Stop<PyErr>) -> PyErr {
            match stop {
                cell_flat::Stop::Raised(error) => error,
                cell_flat::Stop::Cycle => {
                    pyo3::exceptions::PyRecursionError::new_err("maximum recursion depth exceeded")
                }
                cell_flat::Stop::Unturned(unturned) => PyValueError::new_err(unturned.to_string()),
            }
        }

        /// The objects that a walk holds, for the collector.
        fn traverse_walk<J: Joining>(
            walk: &cell_flat::Walk<J>,
            visit: &PyVisit<'_>,
        ) -> Result<(), PyTraverseError> {
            for frame in walk.held() {
                visit.call(&frame.cell)?;
                J::traverse(&frame.path, visit)?;
                if let Some(shapes) = &frame.shapes {
                    visit.call(shapes)?;
                }
                if let Some(instances) = &frame.instances {
                    visit.call(instances)?;
                }
            }
            Ok(())
        }

        /// A walk of a cell's shapes (`CellBase.flat`): an iterator, as the
        /// Python's generator was, each shape given as it is reached.
        #[pyclass(name = "Flat", module = "ledare.layout.cell")]
        pub(super) struct PyFlat {
            walk: cell_flat::Walk<ShapePaths>,
            /// The path of the frame that gave the last shape, by the
            /// frame's serial: a frame gives its shapes one after another,
            /// so that the walk holds one path, however deep.
            held: Option<(u64, Py<PyString>)>,
            /// Whether a step is running, which a call of `next` from
            /// within it, a finalizer's or another thread's, finds, as it
            /// found a generator's.
            running: bool,
        }

        #[pymethods]
        impl PyFlat {
            fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
                slf
            }

            /// The next shape and its path, StopIteration once there is
            /// none, and after the walk has raised, as after a generator's.
            /// The walk is taken out of the iterator while it reads, so
            /// that no borrow of it is held while Python allocates.
            fn __next__(slf: &Bound<'_, Self>) -> PyResult<(Py<PyString>, Py<PyShape>)> {
                let py = slf.py();
                let (mut walk, mut held) = {
                    let mut flat = slf.borrow_mut();
                    if flat.running {
                        return Err(already_executing());
                    }
                    flat.running = true;
                    (std::mem::take(&mut flat.walk), flat.held.take())
                };
                let found = match walk.next_shape(&mut Reading(py)) {
                    Ok(Some((shape, at))) => Self::placed(py, &mut walk, &mut held, shape, at),
                    Ok(None) => Err(pyo3::exceptions::PyStopIteration::new_err(())),
                    Err(stop) => Err(stopped(stop)),
                };
                if found.is_err() {
                    held = None;
                }
                // The empty walk that stood in, dropped once the iterator
                // is no longer borrowed.
                let _stood_in = {
                    let mut flat = slf.borrow_mut();
                    flat.running = false;
                    (
                        std::mem::replace(&mut flat.walk, walk),
                        std::mem::replace(&mut flat.held, held),
                    )
                };
                found
            }

            fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
                traverse_walk(&self.walk, &visit)?;
                if let Some((_, path)) = &self.held {
                    visit.call(path)?;
                }
                Ok(())
            }

            /// The collector's clearing of a cycle: the walk ended, its
            /// objects dropped once the iterator is no longer borrowed.
            fn __clear__(slf: &Bound<'_, Self>) {
                let _cleared = slf
                    .try_borrow_mut()
                    .map(|mut flat| (std::mem::take(&mut flat.walk), flat.held.take()));
            }
        }

        impl PyFlat {
            /// `shape`, of the cell of the walk's frame `at`, with its
            /// path: the top cell's own as it is, any other placed once;
            /// one that passes 64 bits ends the walk (OverflowError).
            fn placed(
                py: Python<'_>,
                walk: &mut cell_flat::Walk<ShapePaths>,
                held: &mut Option<(u64, Py<PyString>)>,
                shape: Py<PyShape>,
                at: usize,
            ) -> PyResult<(Py<PyString>, Py<PyShape>)> {
                if at == 0 {
                    return Ok((intern!(py, "").clone().unbind(), shape));
                }
                let serial = walk.frames()[at].serial();
                let path = match held {
                    Some((of, path)) if *of == serial => path.clone_ref(py),
                    _ => {
                        let path = Self::path_of(py, &walk.frames()[1..=at])?;
                        // The path held before, dropped after the walk is
                        // put back.
                        let _before = held.replace((serial, path.clone_ref(py)));
                        path
                    }
                };
                let frame = &walk.frames()[at];
                let own = shape.get();
                let Some(rect) = frame.placed.rect(&own.rect.get().rect) else {
                    let _ended = walk.end();
                    return Err(past_64_bits());
                };
                let placed = PyShape {
                    layer: own.layer.clone_ref(py),
                    rect: Py::new(py, PyRect::value(py, rect)?)?,
                    net: own.net.clone_ref(py),
                    source: own.source,
                    relaxed_strip: own.relaxed_strip,
                    scope: own.scope.clone_ref(py),
                };
                Ok((path, Py::new(py, placed)?))
            }

            /// The path of the shapes of the last of `frames`, the frames
            /// below the top down to it, each its instance's name: those
            /// names, up to the last that isn't "", joined by "/", as the
            /// Python's join from the bottom up left out the names of ""
            /// below every other.
            fn path_of(
                py: Python<'_>,
                frames: &[cell_flat::Entered<ShapePaths>],
            ) -> PyResult<Py<PyString>> {
                let mut names = Vec::with_capacity(frames.len());
                for frame in frames {
                    if let Some(name) = &frame.path {
                        names.push(name.bind(py).clone());
                    }
                }
                let mut last = names.len();
                while last > 0 && names[last - 1].is_empty()? {
                    last -= 1;
                }
                if last == 0 {
                    return Ok(intern!(py, "").clone().unbind());
                }
                let joined = intern!(py, "/")
                    .call_method1(intern!(py, "join"), (PyList::new(py, &names[..last])?,))?;
                Ok(joined.cast_into::<PyString>()?.unbind())
            }
        }

        /// The error of a step of a walk asked for from within a step of
        /// its own, as a generator's.
        fn already_executing() -> PyErr {
            PyValueError::new_err("generator already executing")
        }

        /// A walk of a cell's cells (`CellBase.walk`): an iterator, as the
        /// Python's generator was, each cell given as it is reached.
        #[pyclass(name = "Walk", module = "ledare.layout.cell")]
        pub(super) struct PyWalk {
            walk: cell_flat::Walk<CellPaths>,
            /// Whether a step is running, as `Flat`'s.
            running: bool,
        }

        #[pymethods]
        impl PyWalk {
            fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
                slf
            }

            /// The next cell and its path, StopIteration once there is
            /// none, and after the walk has raised, as after a generator's.
            fn __next__(slf: &Bound<'_, Self>) -> PyResult<(Py<PyString>, CellObject)> {
                let py = slf.py();
                let mut walk = {
                    let mut walking = slf.borrow_mut();
                    if walking.running {
                        return Err(already_executing());
                    }
                    walking.running = true;
                    std::mem::take(&mut walking.walk)
                };
                let found = match walk.next_cell(&mut Reading(py)) {
                    Ok(Some(at)) => {
                        let frame = &walk.frames()[at];
                        Ok((
                            frame.path.clone_ref(py),
                            CellObject(frame.cell.clone_ref(py).into_any()),
                        ))
                    }
                    Ok(None) => Err(pyo3::exceptions::PyStopIteration::new_err(())),
                    Err(stop) => Err(stopped(stop)),
                };
                let _stood_in = {
                    let mut walking = slf.borrow_mut();
                    walking.running = false;
                    std::mem::replace(&mut walking.walk, walk)
                };
                found
            }

            fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
                traverse_walk(&self.walk, &visit)
            }

            /// The collector's clearing of a cycle, as `Flat`'s.
            fn __clear__(slf: &Bound<'_, Self>) {
                let _cleared = slf
                    .try_borrow_mut()
                    .map(|mut walk| std::mem::take(&mut walk.walk));
            }
        }

        /// A str's text as bytes: its UTF-8, a lone surrogate as Python's
        /// "surrogatepass" writes it, so that two strs are equal where
        /// their bytes are and order by code point as their bytes do.
        fn text_bytes(text: &Bound<'_, PyString>) -> PyResult<Vec<u8>> {
            if let Ok(found) = text.to_str() {
                return Ok(found.as_bytes().to_vec());
            }
            let py = text.py();
            let encoded = text.call_method1(intern!(py, "encode"), ("utf-8", "surrogatepass"))?;
            Ok(encoded.cast::<pyo3::types::PyBytes>()?.as_bytes().to_vec())
        }

        /// The flatten of a cell's subcells (subcells.py's `flatten`), its
        /// parts on the extension's lists, the crate `flatten`'s: the
        /// subcells that the cell places, in their names' order, each
        /// occurrence its place (`slots`, by the instance's identity); each
        /// moved into the cell, its shapes and the instances that it places;
        /// the plan of its dummies; and the subcells' instances removed, an
        /// occurrence each move, once all are moved (`pending`, by the
        /// instance's identity, how many). The records, cell.py's
        /// dataclasses, subcells.py moves itself, until they are Rust's.
        #[pyclass(name = "SubcellsFlattening", module = "ledare.layout.cell")]
        pub(super) struct PySubcellsFlattening {
            cell: Py<PyCellBase>,
            placed: Placed,
            slots: ::flatten::Slots<usize>,
            names: ::flatten::Names<Vec<u8>>,
            dummies: Option<::flatten::Dummies<Vec<u8>>>,
            pending: std::collections::HashMap<usize, usize>,
        }

        #[pymethods]
        impl PySubcellsFlattening {
            /// The flatten of `cell`, exactly a `Cell`: its instances read,
            /// each's name and whether its cell is a subcell (`Cell.subcell`,
            /// exactly a bool), as the Python's `sorted` read them.
            #[new]
            fn new(cell: CellObject, py: Python<'_>) -> PyResult<Self> {
                let cell = a_cell(cell, py, "cell")?
                    .into_bound(py)
                    .cast_into::<PyCellBase>()?;
                let held = cell.borrow().placed(py);
                let mut names = Vec::with_capacity(held.len());
                let mut subcells = Vec::new();
                for instance in held {
                    let (name, placed) = {
                        let read = instance.bind(py).borrow();
                        (
                            read.name.clone_ref(py),
                            PyInstance::uncleared(&read.cell, py)?,
                        )
                    };
                    let name = text_bytes(name.bind(py))?;
                    let flag = placed.bind(py).getattr(intern!(py, "subcell"))?;
                    let Ok(flag) = flag.cast_exact::<PyBool>() else {
                        return Err(PyTypeError::new_err(format!(
                            "a Cell's subcell must be a bool, not {}",
                            type_name(&flag)?
                        )));
                    };
                    if flag.is_true() {
                        subcells.push((name.clone(), instance));
                    }
                    names.push(name);
                }
                let keys: Vec<&[u8]> = subcells.iter().map(|(name, _)| name.as_slice()).collect();
                let order = ::flatten::order(&keys);
                let mut subcells: Vec<Option<Py<PyInstance>>> = subcells
                    .into_iter()
                    .map(|(_, instance)| Some(instance))
                    .collect();
                let placed: Vec<Py<PyInstance>> = order
                    .into_iter()
                    .filter_map(|at| subcells[at].take())
                    .collect();
                let slots = ::flatten::Slots::new(placed.iter().map(|p| p.as_ptr() as usize));
                Ok(PySubcellsFlattening {
                    cell: cell.unbind(),
                    placed: Placed {
                        items: placed,
                        read: std::sync::atomic::AtomicUsize::new(0),
                    },
                    slots,
                    names: ::flatten::Names::new(names),
                    dummies: None,
                    pending: std::collections::HashMap::new(),
                })
            }

            /// The subcells' instances, in the order of their names.
            #[getter]
            fn placed(&self, py: Python<'_>) -> Vec<Py<PyInstance>> {
                self.placed
                    .iter()
                    .map(|instance| instance.clone_ref(py))
                    .collect()
            }

            /// How many reads of the subcells' instances `placed` and
            /// `move` have made: each instance once by `placed`, and once by
            /// its `move`, which finds it by its place, which a test holds,
            /// where a reading of the instances before it read them all.
            #[getter]
            fn instances_read(&self) -> usize {
                self.placed.read.load(std::sync::atomic::Ordering::Relaxed)
            }

            /// The plan of the dummies begun: `taken`, exactly a set of
            /// strs, the names that a new dummy may not take, and `keys`,
            /// exactly a list of bytes, the cell's dummies' keys
            /// (subcells.py's `_key`), in their order.
            fn plan_dummies(
                slf: &Bound<'_, Self>,
                taken: &Bound<'_, PyAny>,
                keys: &Bound<'_, PyAny>,
            ) -> PyResult<()> {
                let taken = names_taken(taken)?;
                let keys = dummy_keys(keys)?;
                slf.borrow_mut().dummies = Some(::flatten::Dummies::new(keys, taken));
                Ok(())
            }

            /// Where each of a subcell's dummies goes, of `keys`, exactly a
            /// list of bytes, their keys (subcells.py's `_key`), in their
            /// order: the place among the cell's dummies of the one that it
            /// joins, or the number of the new one that it is, "dummy" and
            /// the number.
            fn place_dummies(
                slf: &Bound<'_, Self>,
                keys: &Bound<'_, PyAny>,
            ) -> PyResult<Vec<(Option<usize>, Option<u64>)>> {
                let keys = dummy_keys(keys)?;
                let mut flattening = slf.borrow_mut();
                let Some(dummies) = flattening.dummies.as_mut() else {
                    return Err(PyValueError::new_err("the dummies' plan isn't begun"));
                };
                Ok(keys
                    .into_iter()
                    .map(|key| match dummies.place(key) {
                        ::flatten::Dummy::Joined(at) => (Some(at), None),
                        ::flatten::Dummy::New(number) => (None, Some(number)),
                    })
                    .collect())
            }

            /// The subcell placed as `instance`, an occurrence of `placed`
            /// that isn't moved yet, the first, found by its place, moved
            /// into the cell, as subcells.py's `_moved` moved it, in its
            /// order and words: its instance removed, an occurrence, by
            /// `done`, or at once where the subcell holds the cell's own
            /// list of instances, which it then reads without it, as the
            /// Python's `list.remove` left it; its name freed;
            /// each of its shapes where its placement puts it, of the scope
            /// of its drawing's path (`within`) but where the drawing is a
            /// block that the subcell places, which stands at its own path
            /// in the cell; then each instance that it places placed again,
            /// as `Cell.place` places one, its name refused where the cell
            /// has one (by its hash, not by reading the instances), its
            /// transform composed with the subcell's first, as the Python's
            /// assignment made it before it placed.
            #[pyo3(name = "move")]
            fn moved(slf: &Bound<'_, Self>, instance: &Bound<'_, PyAny>) -> PyResult<()> {
                let py = slf.py();
                let at = instance.as_ptr() as usize;
                let (cell, known) = {
                    let mut flattening = slf.borrow_mut();
                    let slot = flattening.slots.take(&at);
                    let known = slot
                        .and_then(|slot| flattening.placed.get(slot))
                        .is_some_and(|placed| placed.as_ptr() as usize == at);
                    (flattening.cell.clone_ref(py), known)
                };
                if !known {
                    return Err(PyValueError::new_err(
                        "instance must be a subcell's of placed that isn't moved",
                    ));
                }
                let cell = cell.into_bound(py);
                let instance = instance.cast::<PyInstance>()?;
                let (path, t, sub) = {
                    let read = instance.borrow();
                    (
                        read.name.clone_ref(py),
                        read.transform.get().transform,
                        PyInstance::uncleared(&read.cell, py)?,
                    )
                };
                let sub = sub.into_bound(py).cast_into::<PyCellBase>()?;
                let instances = cell.borrow().instances.clone_ref(py);
                *slf.borrow_mut().pending.entry(at).or_insert(0) += 1;
                if sub.borrow().instances.as_ptr() == instances.as_ptr() {
                    // The subcell reads the cell's own list: every instance
                    // that the flatten has taken removed first, this one
                    // among them, as each subcell's `list.remove` had.
                    let mut pending = std::mem::take(&mut slf.borrow_mut().pending);
                    remove_pending(instances.bind(py), &mut pending);
                }
                let path_bytes = text_bytes(path.bind(py))?;
                slf.borrow_mut().names.remove(&path_bytes);
                let (shapes, children) = {
                    let read = sub.borrow();
                    (read.drawn(py), read.placed(py))
                };
                let mut blocks = std::collections::HashSet::new();
                let mut placing = Vec::with_capacity(children.len());
                for child in children {
                    let (name, placed, transform) = {
                        let read = child.bind(py).borrow();
                        (
                            read.name.clone_ref(py),
                            PyInstance::uncleared(&read.cell, py)?,
                            read.transform.get().transform,
                        )
                    };
                    blocks.insert(text_bytes(name.bind(py))?);
                    placing.push((name, placed, transform));
                }
                let mut moved = Vec::with_capacity(shapes.len());
                for shape in shapes {
                    let own = shape.get();
                    let rect = t
                        .checked_rect(&own.rect.get().rect)
                        .ok_or_else(past_64_bits)?;
                    let scope_bytes = text_bytes(own.scope.bind(py))?;
                    let scope = if blocks.contains(::flatten::head(&scope_bytes)) {
                        own.scope.clone_ref(py)
                    } else if scope_bytes.is_empty() {
                        path.clone_ref(py)
                    } else {
                        path.bind(py)
                            .add("/")?
                            .add(own.scope.bind(py))?
                            .cast_into::<PyString>()?
                            .unbind()
                    };
                    moved.push(Py::new(
                        py,
                        PyShape {
                            layer: own.layer.clone_ref(py),
                            rect: Py::new(py, PyRect::value(py, rect)?)?,
                            net: own.net.clone_ref(py),
                            source: own.source,
                            relaxed_strip: own.relaxed_strip,
                            scope,
                        },
                    )?);
                }
                let held = cell.borrow().shapes.clone_ref(py);
                held.bind(py).borrow_mut().items.extend(moved);
                for (name, placed, transform) in placing {
                    // `cell.place(...).transform = child.transform.then(t)`:
                    // the transform first, then the placing.
                    let composed = transform.checked_then(&t).ok_or_else(past_64_bits)?;
                    PyCellBase::check_open(&cell)?;
                    let placed = a_cell(CellObject(placed), py, "cell")?;
                    let (frozen, placed_name) = {
                        let read = placed.bind(py).cast::<PyCellBase>()?.borrow();
                        (read.frozen, read.name.clone_ref(py))
                    };
                    if !frozen {
                        return Err(cell_error(
                            py,
                            intern!(py, "{} must be finished before it is placed"),
                            (placed_name,),
                        ));
                    }
                    let name_bytes = text_bytes(name.bind(py))?;
                    if !slf.borrow_mut().names.place(name_bytes) {
                        let own = cell.borrow().name.clone_ref(py);
                        return Err(cell_error(
                            py,
                            intern!(py, "{} already has an instance {}"),
                            (own, name),
                        ));
                    }
                    let instance = Py::new(
                        py,
                        PyInstance {
                            name,
                            transform: Py::new(py, PyTransform::from(composed))?,
                            cell: Some(placed),
                            parent: Some(cell.clone().into_any().unbind()),
                        },
                    )?;
                    let instances = cell.borrow().instances.clone_ref(py);
                    instances.bind(py).borrow_mut().items.push(instance);
                }
                Ok(())
            }

            /// The moved subcells' instances that aren't removed yet removed
            /// from the cell (`remove_pending`).
            fn done(slf: &Bound<'_, Self>) -> PyResult<()> {
                let py = slf.py();
                let (cell, mut pending) = {
                    let mut flattening = slf.borrow_mut();
                    (
                        flattening.cell.clone_ref(py),
                        std::mem::take(&mut flattening.pending),
                    )
                };
                let instances = cell.bind(py).borrow().instances.clone_ref(py);
                remove_pending(instances.bind(py), &mut pending);
                Ok(())
            }

            fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
                visit.call(&self.cell)?;
                for instance in &self.placed.items {
                    visit.call(instance)?;
                }
                Ok(())
            }

            /// The collector's clearing of a cycle: the cell and the
            /// instances let go of once the flattening is no longer
            /// borrowed.
            fn __clear__(slf: &Bound<'_, Self>) {
                let _cleared = slf
                    .try_borrow_mut()
                    .map(|mut flattening| std::mem::take(&mut flattening.placed.items));
            }
        }

        /// The names that a new dummy may not take, exactly a set or a
        /// frozenset of strs, each as its text's bytes (`text_bytes`).
        fn names_taken(taken: &Bound<'_, PyAny>) -> PyResult<std::collections::HashSet<Vec<u8>>> {
            const TAKEN: &str = "taken must be a set of strs";
            if !taken.is_exact_instance_of::<pyo3::types::PySet>()
                && !taken.is_exact_instance_of::<pyo3::types::PyFrozenSet>()
            {
                return Err(PyTypeError::new_err(format!(
                    "{TAKEN}, not {}",
                    type_name(taken)?
                )));
            }
            let mut found = std::collections::HashSet::new();
            for name in taken.try_iter()? {
                let name = name?;
                let Ok(name) = name.cast_exact::<PyString>() else {
                    return Err(PyTypeError::new_err(format!(
                        "{TAKEN}, not one holding a {}",
                        type_name(&name)?
                    )));
                };
                found.insert(text_bytes(name)?);
            }
            Ok(found)
        }

        /// The dummies' keys, `keys`, exactly a list of bytes, each as it is.
        fn dummy_keys(keys: &Bound<'_, PyAny>) -> PyResult<Vec<Vec<u8>>> {
            let Ok(keys) = keys.cast_exact::<PyList>() else {
                return Err(PyTypeError::new_err(format!(
                    "keys must be a list of bytes, not {}",
                    type_name(keys)?
                )));
            };
            let mut found = Vec::with_capacity(keys.len());
            for key in keys.iter() {
                let Ok(key) = key.cast_exact::<pyo3::types::PyBytes>() else {
                    return Err(PyTypeError::new_err(format!(
                        "keys must be a list of bytes, not one holding a {}",
                        type_name(&key)?
                    )));
                };
                found.push(key.as_bytes().to_vec());
            }
            Ok(found)
        }

        /// The subcells' instances in the order of their moving, which
        /// `move` reads by its place, each read counted (`read`), so that a
        /// test sees that finding one reads no other.
        struct Placed {
            items: Vec<Py<PyInstance>>,
            read: std::sync::atomic::AtomicUsize,
        }

        impl Placed {
            /// The instance at `at`, read.
            fn get(&self, at: usize) -> Option<&Py<PyInstance>> {
                self.read.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                self.items.get(at)
            }

            /// The instances, each read as it is given.
            fn iter(&self) -> impl Iterator<Item = &Py<PyInstance>> {
                self.items.iter().inspect(|_| {
                    self.read.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                })
            }
        }

        /// Of each instance that `pending` counts, by its identity, as many
        /// occurrences removed from `instances` as it counts, the first, in
        /// one reading of the list, the rest in their order, as each
        /// subcell's `list.remove` left them; the instances let go of once
        /// the list is no longer borrowed.
        fn remove_pending(
            instances: &Bound<'_, PyInstances>,
            pending: &mut std::collections::HashMap<usize, usize>,
        ) {
            if pending.values().all(|&count| count == 0) {
                return;
            }
            let held = std::mem::take(&mut *instances.borrow_mut().items);
            let mut kept = Vec::with_capacity(held.len());
            let mut removed = Vec::new();
            for instance in held {
                match pending.get_mut(&(instance.as_ptr() as usize)) {
                    Some(count) if *count > 0 => {
                        *count -= 1;
                        removed.push(instance);
                    }
                    _ => kept.push(instance),
                }
            }
            let _stood_in = std::mem::replace(&mut *instances.borrow_mut().items, kept);
            drop(removed);
        }

        #[pymethods]
        impl PyCellBase {
            #[new]
            #[pyo3(signature = (name))]
            fn new(py: Python<'_>, name: Hinted<'_, PyString>) -> PyResult<Self> {
                Ok(PyCellBase {
                    name: a_str(name, "a Cell's name")?,
                    shapes: PyShapes::empty(py)?,
                    instances: PyInstances::empty(py)?,
                    pins: PyPins::empty(py)?,
                    frozen: false,
                })
            }

            #[getter]
            fn name(&self, py: Python<'_>) -> Py<PyString> {
                self.name.clone_ref(py)
            }

            #[setter]
            fn set_name(slf: &Bound<'_, Self>, name: Hinted<'_, PyString>) -> PyResult<()> {
                let name = a_str(name, "a Cell's name")?;
                // The name replaced is dropped once the cell is no longer
                // borrowed, as every object that a cell or its lists
                // replace or remove is.
                let _replaced = std::mem::replace(&mut slf.borrow_mut().name, name);
                Ok(())
            }

            #[getter]
            fn shapes(&self, py: Python<'_>) -> Py<PyShapes> {
                self.shapes.clone_ref(py)
            }

            #[setter]
            fn set_shapes(slf: &Bound<'_, Self>, shapes: Assigned<'_, PyShapes>) -> PyResult<()> {
                let shapes = PyShapes::assigned(&shapes.0)?;
                // The list replaced is dropped once the cell is no longer
                // borrowed.
                let _replaced = std::mem::replace(&mut slf.borrow_mut().shapes, shapes);
                Ok(())
            }

            #[getter]
            fn instances(&self, py: Python<'_>) -> Py<PyInstances> {
                self.instances.clone_ref(py)
            }

            #[setter]
            fn set_instances(
                slf: &Bound<'_, Self>,
                instances: Assigned<'_, PyInstances>,
            ) -> PyResult<()> {
                let instances = PyInstances::assigned(&instances.0)?;
                let _replaced = std::mem::replace(&mut slf.borrow_mut().instances, instances);
                Ok(())
            }

            #[getter]
            fn pins(&self, py: Python<'_>) -> Py<PyPins> {
                self.pins.clone_ref(py)
            }

            #[setter]
            fn set_pins(slf: &Bound<'_, Self>, pins: Assigned<'_, PyPins>) -> PyResult<()> {
                let pins = PyPins::assigned(&pins.0)?;
                let _replaced = std::mem::replace(&mut slf.borrow_mut().pins, pins);
                Ok(())
            }

            #[getter]
            fn frozen(&self) -> bool {
                self.frozen
            }

            /// Finishes the cell; it can't change afterwards.
            fn freeze(&mut self) {
                self.frozen = true;
            }

            fn _check_open(slf: &Bound<'_, Self>) -> PyResult<()> {
                Self::check_open(slf)
            }

            /// Adds a shape of `layer` over `rect`, of `net`, and gives it:
            /// `Shape`'s own, of the values given, so that they are read and
            /// refused as they were.
            #[pyo3(signature = (
                layer: "str",
                rect: "Rect",
                net: "str" = Given::ABSENT,
                source: "int" = Given::ABSENT,
                relaxed_strip: "bool" = Given::ABSENT,
                scope: "str" = Given::ABSENT,
            ))]
            fn add<'py>(
                slf: &Bound<'py, Self>,
                layer: &Bound<'py, PyAny>,
                rect: &Bound<'py, PyAny>,
                net: Given<Bound<'py, PyAny>>,
                source: Given<Bound<'py, PyAny>>,
                relaxed_strip: Given<Bound<'py, PyAny>>,
                scope: Given<Bound<'py, PyAny>>,
            ) -> PyResult<Bound<'py, PyShape>> {
                let py = slf.py();
                Self::check_open(slf)?;
                let empty = || intern!(py, "").clone().into_any();
                let shape = PyShape::type_object(py)
                    .call1((
                        layer,
                        rect,
                        net.0.unwrap_or_else(empty),
                        match source.0 {
                            Some(source) => source,
                            None => 0i64.into_pyobject(py)?.into_any(),
                        },
                        match relaxed_strip.0 {
                            Some(strip) => strip,
                            None => PyBool::new(py, false).to_owned().into_any(),
                        },
                        scope.0.unwrap_or_else(empty),
                    ))?
                    .cast_into::<PyShape>()?;
                let shapes = slf.borrow().shapes.clone_ref(py);
                shapes
                    .bind(py)
                    .borrow_mut()
                    .items
                    .push(shape.clone().unbind());
                Ok(shape)
            }

            /// Places finished cell `cell` as instance `name`, at the
            /// origin. The cell placing it and `cell` are exactly cell.py's
            /// `Cell`, as an `Instance`'s parent and cell are, and `name` is
            /// read as its exact str before it is compared, so that no
            /// caller's code runs while the cell is read.
            #[pyo3(signature = (name: "str", cell))]
            fn place<'py>(
                slf: &Bound<'py, Self>,
                name: Hinted<'py, PyString>,
                cell: CellObject,
            ) -> PyResult<Bound<'py, PyInstance>> {
                let py = slf.py();
                Self::check_open(slf)?;
                let parent = a_cell(
                    CellObject(slf.clone().into_any().unbind()),
                    py,
                    "an Instance's parent",
                )?;
                let cell = a_cell(cell, py, "cell")?;
                let (frozen, placed) = {
                    let placed = cell.bind(py).cast::<PyCellBase>()?.borrow();
                    (placed.frozen, placed.name.clone_ref(py))
                };
                if !frozen {
                    return Err(cell_error(
                        py,
                        intern!(py, "{} must be finished before it is placed"),
                        (placed,),
                    ));
                }
                let name = a_str(name, "an Instance's name")?;
                let key = text_bytes(name.bind(py))?;
                // The list's index answers that no instance has the name,
                // where it stands; else `any(instance.name == name for
                // instance in self.instances)`, of exact strs, as the Python
                // read it: of the instances as they stand, in their order,
                // each compared until the first of the name, which the
                // refusal names as the Python's did. A scan that finds none
                // leaves the names that it read as the list's index, so that
                // the next place reads none.
                let listed = slf.borrow().instances.clone_ref(py);
                if !PyInstances::lacks_name(listed.bind(py), &key) {
                    let (stamp, named) = {
                        let read = listed.bind(py).borrow();
                        (read.items.stamp(), read.snapshot(py))
                    };
                    let renamed = RENAMED.load(std::sync::atomic::Ordering::SeqCst);
                    // The list let go of as the Python's scan held none of it
                    // but the instances that it had yet to read.
                    drop(listed);
                    let mut read = Vec::with_capacity(named.len());
                    for instance in named {
                        INDEXED.with(|count| count.set(count.get() + 1));
                        let other = instance.bind(py).borrow().name.clone_ref(py);
                        if super::same(&other, &name, py)? {
                            let own = slf.borrow().name.clone_ref(py);
                            return Err(cell_error(
                                py,
                                intern!(py, "{} already has an instance {}"),
                                (own, name),
                            ));
                        }
                        read.push(other);
                    }
                    // A full miss: only now is each name read converted to
                    // its text's bytes for the index, so that a refusal
                    // converts none of the names before the one it finds.
                    let mut texts = Vec::with_capacity(read.len());
                    for other in read {
                        CONVERTED.with(|count| count.set(count.get() + 1));
                        texts.push(text_bytes(other.bind(py))?);
                    }
                    let listed = slf.borrow().instances.clone_ref(py);
                    PyInstances::index(listed.bind(py), stamp, renamed, texts);
                }
                let instance = Bound::new(
                    py,
                    PyInstance {
                        name,
                        transform: Py::new(py, PyTransform::new(0, 0, 0, false)?)?,
                        cell: Some(cell),
                        parent: Some(parent),
                    },
                )?;
                let instances = slf.borrow().instances.clone_ref(py);
                PyInstances::push_named(instances.bind(py), instance.clone().unbind(), key);
                Ok(instance)
            }

            /// A cell isn't pickled or copied shallowly, as nothing does
            /// either: a TypeError that names what does instead.
            fn __reduce_ex__(&self, _protocol: &Bound<'_, PyAny>) -> PyResult<()> {
                Err(refused_copy())
            }

            fn __reduce__(&self) -> PyResult<()> {
                Err(refused_copy())
            }

            /// Adds a pin of port `net` on `layer` over `rect`, and gives
            /// it: `Pin`'s own, of the values given.
            #[pyo3(signature = (net: "str", layer: "str", rect: "Rect", scope: "str" = Given::ABSENT))]
            fn pin<'py>(
                slf: &Bound<'py, Self>,
                net: &Bound<'py, PyAny>,
                layer: &Bound<'py, PyAny>,
                rect: &Bound<'py, PyAny>,
                scope: Given<Bound<'py, PyAny>>,
            ) -> PyResult<Bound<'py, PyPin>> {
                let py = slf.py();
                Self::check_open(slf)?;
                let scope = scope
                    .0
                    .unwrap_or_else(|| intern!(py, "").clone().into_any());
                let pin = PyPin::type_object(py)
                    .call1((net, layer, rect, scope))?
                    .cast_into::<PyPin>()?;
                let pins = slf.borrow().pins.clone_ref(py);
                pins.bind(py).borrow_mut().items.push(pin.clone().unbind());
                Ok(pin)
            }

            /// The bounding box of the cell's shapes, pins and instances.
            #[getter]
            fn bbox(slf: &Bound<'_, Self>) -> PyResult<PyRect> {
                PyRect::value(slf.py(), Self::bounds(slf)?)
            }

            /// Every shape in the cell and the cells below it, where it is
            /// in this cell, with the path of instances it is in ("" for
            /// the cell's own shapes, "X1/X3" for a shape two levels down),
            /// depth first, in the order they were drawn and placed.
            /// External cells' shapes aren't known. The cell's own shapes
            /// are themselves; each below is placed once, by its
            /// instances' transforms composed (`cell_flat::Placed`), and
            /// refused where the Python's move of it, level by level,
            /// passed 64 bits (OverflowError).
            fn flat(slf: &Bound<'_, Self>) -> PyFlat {
                PyFlat {
                    walk: cell_flat::Walk::new(slf.clone().unbind(), None, at(slf)),
                    held: None,
                    running: false,
                }
            }

            /// This cell, at `path`, and the cells placed in it, at every
            /// level, each with its path, as `flat` names it ("X1/X3" two
            /// levels down), depth first, in the order they were placed.
            /// `path` is exactly a str, or of a subclass its characters.
            #[pyo3(signature = (path: "str" = Given::ABSENT))]
            fn walk(slf: &Bound<'_, Self>, path: Given<Bound<'_, PyString>>) -> PyResult<PyWalk> {
                let path = super::or_empty(slf.py(), path)?;
                Ok(PyWalk {
                    walk: cell_flat::Walk::new(slf.clone().unbind(), path, at(slf)),
                    running: false,
                })
            }

            fn __deepcopy__<'py>(
                slf: &Bound<'py, Self>,
                memo: &Bound<'py, PyAny>,
            ) -> PyResult<Bound<'py, PyAny>> {
                let py = slf.py();
                let deepcopy = DEEPCOPY.import(py, "copy", "deepcopy")?;
                let (name, shapes, instances, pins, frozen) = {
                    let cell = slf.borrow();
                    (
                        cell.name.clone_ref(py),
                        cell.shapes.clone_ref(py),
                        cell.instances.clone_ref(py),
                        cell.pins.clone_ref(py),
                        cell.frozen,
                    )
                };
                // Made as `copy.deepcopy` made the Python's object, by its
                // class's `__new__`, without its `__init__`.
                let class = slf.get_type();
                let copy = class.call_method1(intern!(py, "__new__"), (&class, name))?;
                memo.set_item(slf.as_ptr() as usize, &copy)?;
                let copied = copy.cast::<PyCellBase>()?;
                let shapes = PyShapes::assigned(&deepcopy.call1((shapes, memo))?)?;
                let _empty = std::mem::replace(&mut copied.borrow_mut().shapes, shapes);
                let instances = PyInstances::assigned(&deepcopy.call1((instances, memo))?)?;
                let _empty = std::mem::replace(&mut copied.borrow_mut().instances, instances);
                let pins = PyPins::assigned(&deepcopy.call1((pins, memo))?)?;
                let _empty = std::mem::replace(&mut copied.borrow_mut().pins, pins);
                // Its records, as `copy.deepcopy` copied the object's
                // `__dict__`, where it has one, as a subclass's has.
                if let Ok(records) = slf.getattr(intern!(py, "__dict__")) {
                    let records = deepcopy.call1((records, memo))?;
                    copy.getattr(intern!(py, "__dict__"))?
                        .call_method1(intern!(py, "update"), (records,))?;
                }
                copied.borrow_mut().frozen = frozen;
                Ok(copy)
            }

            /// The cell's message, cell.proto's `Cell`, as bytes, which
            /// cell.py's `proto` parses: its drawing written here, its
            /// records' bytes, its `_records`, appended (`cell_library`).
            fn _proto_bytes<'py>(
                slf: &Bound<'py, Self>,
            ) -> PyResult<Bound<'py, pyo3::types::PyBytes>> {
                let message = encoded(slf)?.message(None);
                Ok(pyo3::types::PyBytes::new(slf.py(), &message))
            }

            /// A hash of the cell's contents and of the contents of every
            /// cell below it, independent of the order its shapes were added
            /// in: its shapes, placements, pins, dummies and turned devices,
            /// which LVS's reference reads, and what a parent that places it
            /// reads of it, the edges where it abuts and its fill's settings
            /// (the layers that it leaves open, without the reasons, and
            /// whether it is drawn top to bottom, which fill.rs reads of
            /// every placed cell), so that two cells of one name that differ
            /// in those are different cells (`cells`), rather than one
            /// standing for both (`cell_library::fingerprint`).
            fn fingerprint(slf: &Bound<'_, Self>) -> PyResult<String> {
                Walked::default().fingerprint(slf)
            }

            /// This cell and every cell below it, by name. Two different
            /// cells of one name are an error: a GDS has one cell per name.
            fn cells<'py>(slf: &Bound<'py, Self>) -> PyResult<CellsByName<'py>> {
                let py = slf.py();
                let found = PyDict::new(py);
                for (name, cell) in Walked::default().cells(slf)? {
                    found.set_item(name, cell)?;
                }
                Ok(CellsByName(found))
            }

            /// This cell and every cell below it, as cell.proto's `Library`,
            /// as bytes, which cell.py's `library` parses: its cells
            /// (`cells`), sorted by name, each shape's source merged over
            /// every cell of its name that the library reaches (a source
            /// outside the three a KeyError of it), its top cell's name and
            /// `pdk`.
            #[pyo3(signature = (pdk: "str"))]
            fn _library_bytes<'py>(
                slf: &Bound<'py, Self>,
                pdk: &Bound<'py, PyAny>,
            ) -> PyResult<Bound<'py, pyo3::types::PyBytes>> {
                let py = slf.py();
                if !pdk.is_exact_instance_of::<PyString>() {
                    return Err(PyTypeError::new_err(format!(
                        "pdk must be a str, not {}",
                        type_name(pdk)?
                    )));
                }
                let pdk = pdk.cast::<PyString>()?.to_str()?.to_owned();
                let mut walked = Walked::default();
                let found = walked.cells(slf)?;
                let mut messages = Vec::with_capacity(found.len());
                for (_, cell) in &found {
                    messages.push(walked.encoded(cell)?);
                }
                // Every cell that the library reaches, once each, by its
                // object, depth first, as the Python's walk first met them,
                // its shapes' sources merged by name; a cell met again on the
                // walk's own path, when the walk reaches it, in its
                // placements' order, a RecursionError, as the Python's
                // recursion raised, after what its earlier siblings raise.
                let mut sources = cell_library::Sources::default();
                let mut seen = std::collections::HashSet::new();
                let mut stack: Vec<(Bound<'py, PyCellBase>, bool)> = vec![(slf.clone(), false)];
                let mut open = std::collections::HashSet::new();
                while let Some((cell, done)) = stack.pop() {
                    let at = cell.as_ptr() as usize;
                    if done {
                        open.remove(&at);
                        continue;
                    }
                    if open.contains(&at) {
                        return Err(pyo3::exceptions::PyRecursionError::new_err(
                            "maximum recursion depth exceeded",
                        ));
                    }
                    if !seen.insert(at) {
                        continue;
                    }
                    open.insert(at);
                    let encoded = walked.encoded(&cell)?;
                    sources.add(&encoded.name, &encoded.shapes(None)).map_err(
                        |cell_library::UnknownSource(source)| PyKeyError::new_err(source),
                    )?;
                    stack.push((cell.clone(), true));
                    let mut children = Vec::new();
                    let held = cell.borrow().placed(py);
                    for instance in held {
                        let child = PyInstance::uncleared(&instance.bind(py).borrow().cell, py)?;
                        children.push(child.into_bound(py).cast_into::<PyCellBase>()?);
                    }
                    stack.extend(children.into_iter().rev().map(|child| (child, false)));
                }
                // By name, the text that every message's name is, which
                // sorts as Python's strs do.
                let mut named: Vec<(String, std::rc::Rc<Encoded>)> = messages
                    .into_iter()
                    .map(|encoded| (encoded.name.clone(), encoded))
                    .collect();
                named.sort_by(|a, b| a.0.cmp(&b.0));
                let cells: Vec<Vec<u8>> = named
                    .iter()
                    .map(|(_, encoded)| encoded.message(Some(&sources)))
                    .collect();
                let top = slf.borrow().name.clone_ref(py);
                let top = text(&top, py)?;
                Ok(pyo3::types::PyBytes::new(
                    py,
                    &cell_library::library(&cells, &top, &pdk),
                ))
            }

            fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
                visit.call(&self.shapes)?;
                visit.call(&self.instances)?;
                visit.call(&self.pins)?;
                Ok(())
            }
        }

        /// The refusal of an instance's pickle or shallow copy, which names
        /// what copies it.
        fn refused_instance_copy() -> PyErr {
            PyTypeError::new_err(
                "an Instance can't be pickled or copied shallowly: copy it whole with \
                 copy.deepcopy",
            )
        }

        /// A cell placed in another, as instance `name` of the module's
        /// netlist. Move it with `move` or `place` until the cell it is in
        /// is finished.
        ///
        /// Its name, cell and transform are its own, each exactly of its
        /// type, a str, cell.py's `Cell` and a `Transform`, made and set so,
        /// as they were read; and the cell that it is placed in, `_parent`,
        /// whose `_check_open` its moves call. It is an object of its own,
        /// compared and hashed by its identity, copied deeply as
        /// `copy.deepcopy` copied its fields, the copy of it standing for it
        /// in the memo before its fields are copied, so that the copies of
        /// a cell that places it and of a list that holds it hold its one
        /// copy, whichever the copy reaches first; its name is copied as its
        /// value, a str's identity being no one's to keep, not as a memo's
        /// stand-in for that str. It can't be subclassed, pickled, copied
        /// shallowly or weakly referenced, nor take attributes of a
        /// caller's.
        #[pyclass(name = "Instance", module = "ledare.layout.cell")]
        pub(super) struct PyInstance {
            name: Py<PyString>,
            transform: Py<PyTransform>,
            /// The cell that it places, and the one that it is placed in,
            /// None only once the collector has cleared it.
            cell: Option<Py<PyAny>>,
            parent: Option<Py<PyAny>>,
        }

        impl PyInstance {
            /// `held`, a cell of the instance's, unless the collector
            /// cleared it, as only a finalizer's code could find.
            fn uncleared(held: &Option<Py<PyAny>>, py: Python<'_>) -> PyResult<Py<PyAny>> {
                held.as_ref()
                    .map(|cell| cell.clone_ref(py))
                    .ok_or_else(|| PyValueError::new_err("the instance was cleared"))
            }

            /// Its cell's bounding box, where it places it: refused where an
            /// edge passes 64 bits (OverflowError), as `Transform.rect`
            /// refused it.
            fn placed_bounds(slf: &Bound<'_, Self>) -> PyResult<geometry::Rect> {
                let py = slf.py();
                let (cell, transform) = {
                    let instance = slf.borrow();
                    (
                        Self::uncleared(&instance.cell, py)?,
                        instance.transform.clone_ref(py),
                    )
                };
                let bounds = PyCellBase::bounds(cell.bind(py).cast::<PyCellBase>()?)?;
                transform
                    .get()
                    .transform
                    .checked_rect(&bounds)
                    .ok_or_else(past_64_bits)
            }

            /// The placed cell's pins of port `net`, or all, where they are
            /// in the cell that the instance is in.
            fn placed_pins(
                slf: &Bound<'_, Self>,
                net: Option<&Bound<'_, PyString>>,
            ) -> PyResult<Vec<PyPin>> {
                let py = slf.py();
                let (cell, transform) = {
                    let instance = slf.borrow();
                    (
                        Self::uncleared(&instance.cell, py)?,
                        instance.transform.clone_ref(py),
                    )
                };
                let pins = cell.bind(py).cast::<PyCellBase>()?.borrow().pinned(py);
                let net = net.map(|net| net.clone().unbind());
                let mut found = Vec::new();
                for pin in pins {
                    let pin = pin.get();
                    let wanted = match &net {
                        Some(net) => super::same(&pin.net, net, py)?,
                        None => true,
                    };
                    if wanted {
                        found.push(pin.transformed(py, transform.bind(py))?);
                    }
                }
                Ok(found)
            }

            /// The cell that it is placed in, its `CellError` where that is
            /// finished.
            fn check_parent(slf: &Bound<'_, Self>) -> PyResult<()> {
                let py = slf.py();
                let parent = Self::uncleared(&slf.borrow().parent, py)?;
                PyCellBase::check_open(parent.bind(py).cast::<PyCellBase>()?)
            }
        }

        /// `net`, exactly a str, as `pins` and `pin` compare it with their
        /// pins' nets: any other a TypeError that names its type.
        fn a_net<'py>(net: &Bound<'py, PyAny>, kind: &str) -> PyResult<Bound<'py, PyString>> {
            if !net.is_exact_instance_of::<PyString>() {
                return Err(PyTypeError::new_err(format!(
                    "net must be {kind}, not {}",
                    type_name(net)?
                )));
            }
            Ok(net.cast::<PyString>()?.clone())
        }

        #[pymethods]
        impl PyInstance {
            #[new]
            #[pyo3(signature = (name, cell, parent))]
            fn new(
                py: Python<'_>,
                name: Hinted<'_, PyString>,
                cell: CellObject,
                parent: CellObject,
            ) -> PyResult<Self> {
                Ok(PyInstance {
                    name: a_str(name, "an Instance's name")?,
                    cell: Some(a_cell(cell, py, "an Instance's cell")?),
                    parent: Some(a_cell(parent, py, "an Instance's parent")?),
                    transform: Py::new(py, PyTransform::new(0, 0, 0, false)?)?,
                })
            }

            #[getter]
            fn name(&self, py: Python<'_>) -> Py<PyString> {
                self.name.clone_ref(py)
            }

            #[setter]
            fn set_name(slf: &Bound<'_, Self>, name: Hinted<'_, PyString>) -> PyResult<()> {
                let name = a_str(name, "an Instance's name")?;
                // The name replaced is dropped once the instance is no
                // longer borrowed, as is every object that its setters and
                // moves replace, so that code that its dropping runs, a weak
                // reference's callback, reads the instance.
                let _replaced = std::mem::replace(&mut slf.borrow_mut().name, name);
                // Every list's index of names stands no more: the instance
                // may be in any of them.
                RENAMED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            }

            #[getter]
            fn cell(&self, py: Python<'_>) -> PyResult<CellObject> {
                Ok(CellObject(Self::uncleared(&self.cell, py)?))
            }

            #[setter]
            fn set_cell(slf: &Bound<'_, Self>, cell: CellObject) -> PyResult<()> {
                let cell = Some(a_cell(cell, slf.py(), "an Instance's cell")?);
                let _replaced = std::mem::replace(&mut slf.borrow_mut().cell, cell);
                Ok(())
            }

            #[getter]
            fn transform(&self, py: Python<'_>) -> Py<PyTransform> {
                self.transform.clone_ref(py)
            }

            #[setter]
            fn set_transform(
                slf: &Bound<'_, Self>,
                transform: Hinted<'_, PyTransform>,
            ) -> PyResult<()> {
                let transform = a_transform(transform)?;
                let _replaced = std::mem::replace(&mut slf.borrow_mut().transform, transform);
                Ok(())
            }

            /// The cell that the instance is placed in.
            #[getter]
            fn _parent(&self, py: Python<'_>) -> PyResult<CellObject> {
                Ok(CellObject(Self::uncleared(&self.parent, py)?))
            }

            /// Moves the instance by (dx, dy).
            #[pyo3(name = "move", signature = (dx: "int", dy: "int"))]
            fn moved<'py>(
                slf: &Bound<'py, Self>,
                dx: &Bound<'py, PyAny>,
                dy: &Bound<'py, PyAny>,
            ) -> PyResult<Bound<'py, Self>> {
                let py = slf.py();
                Self::check_parent(slf)?;
                // Its transform as it stands once its parent is checked,
                // as the Python read it.
                let transform = slf.borrow().transform.clone_ref(py);
                // `Transform.moved`, called as the Python called it, so
                // that its arguments are read and refused as they were.
                let moved = transform
                    .bind(py)
                    .call_method1(intern!(py, "moved"), (dx, dy))?
                    .cast_into::<PyTransform>()?;
                let _replaced = std::mem::replace(&mut slf.borrow_mut().transform, moved.unbind());
                Ok(slf.clone())
            }

            /// Turns the instance about its cell's origin: mirrored about
            /// the x axis if `mirror`, then rotated by `rotation` degrees,
            /// keeping its position.
            #[pyo3(signature = (rotation: "int" = Given::ABSENT, mirror: "bool" = Given::ABSENT))]
            fn orient<'py>(
                slf: &Bound<'py, Self>,
                rotation: Given<Bound<'py, PyAny>>,
                mirror: Given<Bound<'py, PyAny>>,
            ) -> PyResult<Bound<'py, Self>> {
                let py = slf.py();
                Self::check_parent(slf)?;
                let transform = slf.borrow().transform.clone_ref(py);
                let t = transform.get().transform;
                let rotation = match rotation.0 {
                    Some(rotation) => rotation,
                    None => 0i64.into_pyobject(py)?.into_any(),
                };
                let mirror = match mirror.0 {
                    Some(mirror) => mirror,
                    None => PyBool::new(py, false).to_owned().into_any(),
                };
                // `Transform(t.x, t.y, rotation, mirror)`, made as the
                // Python made it, so that its arguments are read and refused
                // as they were.
                let turned = PyTransform::type_object(py)
                    .call1((t.x, t.y, rotation, mirror))?
                    .cast_into::<PyTransform>()?;
                let _replaced = std::mem::replace(&mut slf.borrow_mut().transform, turned.unbind());
                Ok(slf.clone())
            }

            /// Moves the instance so that its bounding box's edges are where
            /// given.
            #[pyo3(signature = (
                *,
                left: "int | None" = None,
                right: "int | None" = None,
                bottom: "int | None" = None,
                top: "int | None" = None,
            ))]
            fn place<'py>(
                slf: &Bound<'py, Self>,
                left: Option<Bound<'py, PyAny>>,
                right: Option<Bound<'py, PyAny>>,
                bottom: Option<Bound<'py, PyAny>>,
                top: Option<Bound<'py, PyAny>>,
            ) -> PyResult<Bound<'py, Self>> {
                let py = slf.py();
                let bbox = Bound::new(py, PyRect::value(py, Self::placed_bounds(slf)?)?)?;
                let edges = bbox.get();
                // The Python's arithmetic, by Python's own operations, of
                // whatever the caller gave.
                let offset = |low: Option<Bound<'py, PyAny>>,
                              high: Option<Bound<'py, PyAny>>,
                              from_low: &Py<pyo3::types::PyInt>,
                              from_high: &Py<pyo3::types::PyInt>|
                 -> PyResult<Bound<'py, PyAny>> {
                    match (low, high) {
                        (Some(low), _) => low.sub(from_low.bind(py)),
                        (None, Some(high)) => high.sub(from_high.bind(py)),
                        (None, None) => Ok(0i64.into_pyobject(py)?.into_any()),
                    }
                };
                let dx = offset(left, right, &edges.x0, &edges.x1)?;
                let dy = offset(bottom, top, &edges.y0, &edges.y1)?;
                Self::moved(slf, &dx, &dy)
            }

            /// The placed cell's bounding box, where the instance puts it.
            #[getter]
            fn bbox(slf: &Bound<'_, Self>) -> PyResult<PyRect> {
                PyRect::value(slf.py(), Self::placed_bounds(slf)?)
            }

            /// The placed cell's pins, of port `net` or all, where they are
            /// in the cell the instance is in.
            #[pyo3(signature = (net: "str | None" = None))]
            fn pins(slf: &Bound<'_, Self>, net: Option<&Bound<'_, PyAny>>) -> PyResult<Vec<PyPin>> {
                let net = net.map(|net| a_net(net, "a str or None")).transpose()?;
                Self::placed_pins(slf, net.as_ref())
            }

            /// The placed cell's pin of port `net`; it must have exactly
            /// one.
            #[pyo3(signature = (net: "str"))]
            fn pin(slf: &Bound<'_, Self>, net: &Bound<'_, PyAny>) -> PyResult<PyPin> {
                let py = slf.py();
                let net = a_net(net, "a str")?;
                let mut pins = Self::placed_pins(slf, Some(&net))?;
                if pins.len() == 1 {
                    return Ok(pins.remove(0));
                }
                let (name, cell) = {
                    let instance = slf.borrow();
                    (
                        instance.name.clone_ref(py),
                        Self::uncleared(&instance.cell, py)?,
                    )
                };
                let placed = cell.bind(py).cast::<PyCellBase>()?.borrow().named(py);
                Err(cell_error(
                    py,
                    intern!(py, "{} ({}) has {} pins of {!r}"),
                    (name, placed, pins.len(), net),
                ))
            }

            /// A copy of the instance, its fields copied deeply in their
            /// order, name, cell, transform and parent, as `copy.deepcopy`
            /// copied the Python's, the copy standing for the instance in
            /// `memo` before any is copied.
            fn __deepcopy__<'py>(
                slf: &Bound<'py, Self>,
                memo: &Bound<'py, PyAny>,
            ) -> PyResult<Bound<'py, Self>> {
                let py = slf.py();
                let deepcopy = DEEPCOPY.import(py, "copy", "deepcopy")?;
                let (name, cell, transform, parent) = {
                    let instance = slf.borrow();
                    (
                        instance.name.clone_ref(py),
                        Self::uncleared(&instance.cell, py)?,
                        instance.transform.clone_ref(py),
                        Self::uncleared(&instance.parent, py)?,
                    )
                };
                let copy = Bound::new(
                    py,
                    PyInstance {
                        name: name.clone_ref(py),
                        transform: transform.clone_ref(py),
                        cell: Some(cell.clone_ref(py)),
                        parent: Some(parent.clone_ref(py)),
                    },
                )?;
                memo.set_item(slf.as_ptr() as usize, &copy)?;
                let cell = deepcopy.call1((cell, memo))?;
                let transform = deepcopy.call1((transform, memo))?;
                let parent = deepcopy.call1((parent, memo))?;
                let cell = a_cell(CellObject(cell.unbind()), py, "an Instance's cell")?;
                let transform = a_transform(Hinted(transform, PhantomData))?;
                let parent = a_cell(CellObject(parent.unbind()), py, "an Instance's parent")?;
                // The originals that the copy held until now are dropped once
                // it is no longer borrowed.
                let _originals = {
                    let mut copied = copy.borrow_mut();
                    (
                        copied.cell.replace(cell),
                        std::mem::replace(&mut copied.transform, transform),
                        copied.parent.replace(parent),
                    )
                };
                Ok(copy)
            }

            /// An instance isn't pickled or copied shallowly, as nothing
            /// does either: a TypeError that names what copies it.
            fn __reduce_ex__(&self, _protocol: &Bound<'_, PyAny>) -> PyResult<()> {
                Err(refused_instance_copy())
            }

            fn __reduce__(&self) -> PyResult<()> {
                Err(refused_instance_copy())
            }

            fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
                if let Some(cell) = &self.cell {
                    visit.call(cell)?;
                }
                if let Some(parent) = &self.parent {
                    visit.call(parent)?;
                }
                Ok(())
            }

            /// The collector's clearing of a cycle: its cells taken out under
            /// a short borrow and dropped after it, so that code that their
            /// dropping runs can read the instance; an instance borrowed at
            /// that moment, as no code of the extension's leaves one while
            /// Python runs, is left as it is, as clearing may.
            fn __clear__(slf: &Bound<'_, Self>) {
                let _cleared = slf
                    .try_borrow_mut()
                    .map(|mut instance| (instance.cell.take(), instance.parent.take()));
            }
        }
    }

    /// How far apart `a` and `b` face each other along x or along y, under
    /// `space`, the strip between their facing edges within their common
    /// extent across them, and that extent, exact; None where they don't
    /// so face (`geometry::Rect::facing_strip`): connectivity.py's
    /// `facing_gap`, which makes its `Facing` of them.
    #[pyfunction]
    fn facing_gap<'py>(
        py: Python<'py>,
        a: &Bound<'_, PyRect>,
        b: &Bound<'_, PyRect>,
        space: i64,
    ) -> PyResult<Option<(i64, PyRect, Bound<'py, PyInt>)>> {
        a.get()
            .rect
            .facing_strip(&b.get().rect, space)
            .map(|(gap, strip, across)| Ok((gap, PyRect::value(py, strip)?, wide_int(py, across))))
            .transpose()
    }

    // The readers that the bindings below share (proposals/layout_in_rust.md,
    // step 3): each binding takes exactly the types that its Python states,
    // and refuses any other with a TypeError that says what it got, never
    // reading another value otherwise than its Python did; names are valid
    // Unicode text, and lengths ints of 64 bits, as no layout's are past
    // them.

    /// The name of a value's type, as a refusal says what it got.
    fn type_name(value: &Bound<'_, PyAny>) -> PyResult<String> {
        Ok(value.get_type().name()?.to_string())
    }

    /// A str of the checks', which must be valid Unicode text, as every
    /// netlist's names are: its own words, or a UnicodeEncodeError where it
    /// holds a lone surrogate, which UTF-8 holds none of.
    fn unicode_text(value: &Bound<'_, PyString>) -> PyResult<String> {
        Ok(value.to_str()?.to_owned())
    }

    /// `mapping`'s items, which must be exactly a dict whose keys are exactly
    /// strs, each key's value read by `value`, given the key's repr, which
    /// a refusal quotes as Python does, in its order: any other a TypeError
    /// that names its type, `what` naming the argument and what it must be,
    /// never a reading of another mapping's `items` or `get`. A refusal
    /// calls nothing of the value that it refuses, whose `__repr__` could
    /// raise in its place; an exact str's repr can't.
    fn exact_items<T>(
        mapping: &Bound<'_, PyAny>,
        what: &str,
        value: impl FnMut(&str, &Bound<'_, PyAny>) -> PyResult<T>,
    ) -> PyResult<Vec<(String, T)>> {
        exact_items_by(mapping, what, unicode_text, value)
    }

    /// [`exact_items`], each key read by `read_key`.
    fn exact_items_by<T>(
        mapping: &Bound<'_, PyAny>,
        what: &str,
        mut read_key: impl FnMut(&Bound<'_, PyString>) -> PyResult<String>,
        mut value: impl FnMut(&str, &Bound<'_, PyAny>) -> PyResult<T>,
    ) -> PyResult<Vec<(String, T)>> {
        let Ok(dict) = mapping.cast::<PyDict>() else {
            return Err(PyTypeError::new_err(format!(
                "{what}, not {}",
                type_name(mapping)?
            )));
        };
        if !dict.is_exact_instance_of::<PyDict>() {
            return Err(PyTypeError::new_err(format!(
                "{what}, not {}",
                type_name(mapping)?
            )));
        }
        dict.iter()
            .map(|(key, item)| {
                if !key.is_exact_instance_of::<PyString>() {
                    return Err(PyTypeError::new_err(format!(
                        "{what}, not one with a key of type {}",
                        type_name(&key)?
                    )));
                }
                let name = read_key(key.cast::<PyString>()?)?;
                let found = value(&key.repr()?.to_string(), &item)?;
                Ok((name, found))
            })
            .collect()
    }

    /// `value`, which must be exactly of `class`, its name `kind`: any
    /// other a TypeError that names its type and `what` it was given as.
    fn exactly<'py>(
        value: Bound<'py, PyAny>,
        class: &Bound<'py, PyType>,
        what: &str,
        kind: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        if !value.get_type().is(class) {
            return Err(PyTypeError::new_err(format!(
                "{what} must be {kind}, not {}",
                type_name(&value)?
            )));
        }
        Ok(value)
    }

    /// `value`'s items, which must be exactly a list or a tuple, read
    /// whole: any other a TypeError that names its type.
    fn listed<'py>(value: &Bound<'py, PyAny>, what: &str) -> PyResult<Vec<Bound<'py, PyAny>>> {
        if !value.is_exact_instance_of::<PyList>() && !value.is_exact_instance_of::<PyTuple>() {
            return Err(PyTypeError::new_err(format!(
                "{what} must be a list or a tuple, not {}",
                type_name(value)?
            )));
        }
        let items: Vec<_> = value.try_iter()?.collect::<PyResult<_>>()?;
        read_items(items.len());
        Ok(items)
    }

    thread_local! {
        /// How many items the shared readers of a sequence (`listed`,
        /// `exact_shapes`, a cell's `Shapes`' snapshot, the landings' walk)
        /// have taken from a list, a tuple or a cell's list on this
        /// thread, which tests count (`sequence_reads`).
        static SEQUENCE_READS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }

    /// Counts `items` taken from a sequence (`SEQUENCE_READS`).
    fn read_items(items: usize) {
        SEQUENCE_READS.with(|reads| reads.set(reads.get() + items as u64));
    }

    /// How many refs that a walk of a cell's list kept were dropped on this
    /// thread while the list was still borrowed for it, which a test
    /// counts: none should be, as a drop could run code that changes the
    /// list (`cells::shapes_kept`).
    #[pyfunction]
    fn walked_drops() -> u64 {
        cells::WALKED_DROPS.with(std::cell::Cell::get)
    }

    /// How many items the shared readers of a sequence have taken from a
    /// list, a tuple or a cell's list on this thread so far, which tests
    /// count: a binding that reads none of a sequence that it is given
    /// takes none, and one that walks it once takes each item once.
    #[pyfunction]
    fn sequence_reads() -> u64 {
        SEQUENCE_READS.with(std::cell::Cell::get)
    }

    /// How many instances' names `Cell.place` has read on this thread so
    /// far, which a test counts: never more than the Python's scan read,
    /// and none where the list's index stands and lacks the name
    /// (`PyInstances::lacks_name`).
    #[pyfunction]
    fn indexed_names() -> u64 {
        cells::INDEXED.with(std::cell::Cell::get)
    }

    /// How many of the names that it read `Cell.place` has converted to
    /// bytes for its list's index on this thread so far, which a test
    /// counts: none for a refusal, each name once for a scan that finds none.
    #[pyfunction]
    fn converted_names() -> u64 {
        cells::CONVERTED.with(std::cell::Cell::get)
    }

    /// How many names the index of the instances list `instances` holds,
    /// where it holds one, which a test reads: none once the list changes.
    #[pyfunction]
    fn indexed_held(instances: &Bound<'_, PyAny>) -> PyResult<Option<usize>> {
        let list = instances.cast::<cells::PyInstances>()?;
        Ok(cells::PyInstances::held(list))
    }

    /// An exact str's text, which must be valid Unicode text.
    fn exact_text(value: &Bound<'_, PyAny>, what: &str) -> PyResult<String> {
        if !value.is_exact_instance_of::<PyString>() {
            return Err(PyTypeError::new_err(format!(
                "{what} must be a str, not {}",
                type_name(value)?
            )));
        }
        unicode_text(value.cast::<PyString>()?)
    }

    // connectivity's checks (`connectivity`), which connectivity.py calls,
    // take exactly what it states, as the pins' do: `Shape`s, `Pin`s and
    // its `PlacedPin`s, each refused otherwise with a TypeError that names
    // its type, never read by its attributes; their names valid Unicode
    // text.

    /// A problem of connectivity's as connectivity.py makes its `Problem`
    /// of it: its kind and its words.
    fn problems_out(found: Vec<::connectivity::Problem>) -> Vec<(&'static str, String)> {
        found.into_iter().map(|p| (p.kind, p.message)).collect()
    }

    /// A `Shape`'s or a `Pin`'s layer, rectangle and net, read from the
    /// value itself, its strs where Python holds them: a lone surrogate in
    /// one, which UTF-8 holds none of, a UnicodeEncodeError.
    fn held(
        py: Python<'_>,
        layer: &Py<PyString>,
        rect: &Py<PyRect>,
        net: &Py<PyString>,
    ) -> PyResult<Read> {
        Ok(Read {
            layer: layer.bind(py).clone().try_into()?,
            rect: rect.get().rect,
            net: net.bind(py).clone().try_into()?,
        })
    }

    /// `shape`, which must be exactly a `Shape`, any other value a TypeError
    /// that names its type and `what` it was given as.
    fn exact_shape(shape: &Bound<'_, PyAny>, what: &str) -> PyResult<Read> {
        let Ok(shape) = shape.cast::<PyShape>() else {
            return Err(PyTypeError::new_err(format!(
                "{what} must be Shapes, not {}",
                type_name(shape)?
            )));
        };
        let held_shape = shape.get();
        held(
            shape.py(),
            &held_shape.layer,
            &held_shape.rect,
            &held_shape.net,
        )
    }

    /// Each of `shapes`, which must be exactly a `Shape`, any other value a
    /// TypeError that names its type and `what` it was given as.
    fn exact_shapes(shapes: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<Read>> {
        let py = shapes.py();
        shapes
            .try_iter()?
            .map(|shape| {
                let shape = shape?;
                read_items(1);
                let Ok(shape) = shape.cast::<PyShape>() else {
                    return Err(PyTypeError::new_err(format!(
                        "{what} must be Shapes, not {}",
                        type_name(&shape)?
                    )));
                };
                let shape = shape.get();
                held(py, &shape.layer, &shape.rect, &shape.net)
            })
            .collect()
    }

    /// A `Pin`'s layer, rectangle and net, `pin` exactly a `Pin`, any other
    /// value a TypeError that names its type and `what` it was given as.
    fn exact_pin(pin: &Bound<'_, PyAny>, what: &str) -> PyResult<Read> {
        let Ok(pin) = pin.cast::<PyPin>() else {
            return Err(PyTypeError::new_err(format!(
                "{what} must be Pins, not {}",
                type_name(pin)?
            )));
        };
        let held_pin = pin.get();
        held(pin.py(), &held_pin.layer, &held_pin.rect, &held_pin.net)
    }

    /// Each of `pins`, exactly `Pin`s (`exact_pin`).
    fn exact_pins(pins: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<Read>> {
        pins.try_iter()?.map(|pin| exact_pin(&pin?, what)).collect()
    }

    /// connectivity.py's `PlacedPin`, which `floating` takes exactly.
    static PLACED_PIN: PyOnceLock<Py<PyType>> = PyOnceLock::new();

    /// What `floating` reads of a placed cell's pin (`PlacedPin`): its
    /// instance, its port, its pin and whether its cell was drawn
    /// elsewhere, its strs where Python holds them.
    struct ReadPlaced {
        instance: PyBackedStr,
        port: PyBackedStr,
        pin: Read,
        elsewhere: bool,
    }

    /// One of a `PlacedPin`'s fields, `field`, exactly a `T`: any other
    /// value a TypeError that names the field and the value's type.
    fn placed_field<'py, T: pyo3::PyTypeInfo>(
        placed: &Bound<'py, PyAny>,
        field: &Bound<'py, PyString>,
    ) -> PyResult<Bound<'py, T>> {
        let value = placed.getattr(field)?;
        if !value.is_exact_instance_of::<T>() {
            return Err(PyTypeError::new_err(format!(
                "placed must be PlacedPins of a str instance and port and a bool \
                 elsewhere, not one whose {field} is of type {}",
                type_name(&value)?
            )));
        }
        Ok(value.cast_into::<T>()?)
    }

    /// Each of `placed`, which must be exactly connectivity.py's
    /// `PlacedPin`, of an exact str instance and port, a `Pin` and a bool:
    /// any other value a TypeError that names its type.
    fn read_placed(placed: &Bound<'_, PyAny>) -> PyResult<Vec<ReadPlaced>> {
        let py = placed.py();
        let class = PLACED_PIN.import(py, "ledare.layout.connectivity", "PlacedPin")?;
        placed
            .try_iter()?
            .map(|placed_pin| {
                let placed_pin = placed_pin?;
                if !placed_pin.get_type().is(class) {
                    return Err(PyTypeError::new_err(format!(
                        "placed must be PlacedPins, not {}",
                        type_name(&placed_pin)?
                    )));
                }
                let instance = placed_field::<PyString>(&placed_pin, intern!(py, "instance"))?;
                let port = placed_field::<PyString>(&placed_pin, intern!(py, "port"))?;
                let pin = placed_pin.getattr(intern!(py, "pin"))?;
                let elsewhere = placed_field::<PyBool>(&placed_pin, intern!(py, "elsewhere"))?;
                Ok(ReadPlaced {
                    instance: instance.try_into()?,
                    port: port.try_into()?,
                    pin: exact_pin(&pin, "a PlacedPin's pin")?,
                    elsewhere: elsewhere.is_true(),
                })
            })
            .collect()
    }

    /// The shorts, opens and unconnected cuts among `shapes`, of `tech`'s
    /// rules, but where each piece of a net overlaps one of `exports`, a
    /// subcell's own drawing's pins (`connectivity::check`); the rules'
    /// errors are the `Tech`'s.
    #[pyfunction]
    fn connectivity_check(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        shapes: &Bound<'_, PyAny>,
        exports: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(&'static str, String)>> {
        let read = exact_shapes(shapes, "shapes")?;
        let exported = exact_pins(exports, "exports")?;
        let tech = tech.get();
        let found =
            ::connectivity::check(&self::shapes(&read), &tech.tech, &self::shapes(&exported));
        Ok(problems_out(tech.check(py, found)?))
    }

    /// The floating conductors among `shapes`, those of a cell whose pins
    /// are `pins` and in which `placed`, `PlacedPin`s, stand
    /// (`connectivity::floating`); the rules' errors are the `Tech`'s.
    #[pyfunction]
    fn connectivity_floating(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        shapes: &Bound<'_, PyAny>,
        pins: &Bound<'_, PyAny>,
        placed: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(&'static str, String)>> {
        let read = exact_shapes(shapes, "shapes")?;
        let pinned = exact_pins(pins, "pins")?;
        let placed = read_placed(placed)?;
        let placed: Vec<::connectivity::PlacedPin> = placed
            .iter()
            .map(|p| ::connectivity::PlacedPin {
                instance: &p.instance,
                port: &p.port,
                pin: spacing::Shape {
                    layer: &p.pin.layer,
                    rect: p.pin.rect,
                    net: &p.pin.net,
                },
                elsewhere: p.elsewhere,
            })
            .collect();
        let tech = tech.get();
        let found = ::connectivity::floating(
            &self::shapes(&read),
            &tech.tech,
            &self::shapes(&pinned),
            &placed,
        );
        Ok(problems_out(tech.check(py, found)?))
    }

    /// The net of each n-well of `shapes`, exactly `Shape`s, that one net's
    /// taps tie, by its rectangle, the shape's own
    /// (`connectivity::well_nets`).
    #[pyfunction]
    fn connectivity_well_nets<'py>(shapes: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyDict>> {
        let py = shapes.py();
        let (mut read, mut rects) = (Vec::new(), Vec::new());
        for shape in shapes.try_iter()? {
            let shape = shape?;
            let Ok(shape) = shape.cast::<PyShape>() else {
                return Err(PyTypeError::new_err(format!(
                    "shapes must be Shapes, not {}",
                    type_name(&shape)?
                )));
            };
            let shape = shape.get();
            read.push(held(py, &shape.layer, &shape.rect, &shape.net)?);
            rects.push(shape.rect.clone_ref(py));
        }
        let found = PyDict::new(py);
        for (i, net) in ::connectivity::well_nets(&self::shapes(&read)) {
            found.set_item(&rects[i], net)?;
        }
        Ok(found)
    }

    /// Each of `shapes`, which must be exactly a list or a tuple, read whole
    /// before any of a caller's questions is asked, of exactly `Shape`s
    /// (`exact_shapes`): any other a TypeError that names its type. With the
    /// values themselves, which a notch's site gives back, and which the
    /// caller holds while it reads them, so that no object's address is
    /// another's while the check identifies shapes by theirs.
    fn exact_shape_values<'py>(
        shapes: &Bound<'py, PyAny>,
        what: &str,
    ) -> PyResult<(Vec<Read>, Vec<Bound<'py, PyAny>>)> {
        let py = shapes.py();
        let given = match cells::shape_items(shapes) {
            Some(items) => items,
            None if shapes.is_exact_instance_of::<PyList>()
                || shapes.is_exact_instance_of::<PyTuple>() =>
            {
                shapes.try_iter()?.collect::<PyResult<Vec<_>>>()?
            }
            None => {
                return Err(PyTypeError::new_err(format!(
                    "{what} must be a list or a tuple of Shapes, not {}",
                    type_name(shapes)?
                )));
            }
        };
        let (mut read, mut values) = (Vec::new(), Vec::new());
        for shape in given {
            let Ok(given) = shape.cast::<PyShape>() else {
                return Err(PyTypeError::new_err(format!(
                    "{what} must be Shapes, not {}",
                    type_name(&shape)?
                )));
            };
            let given = given.get();
            read.push(held(py, &given.layer, &given.rect, &given.net)?);
            values.push(shape);
        }
        Ok((read, values))
    }

    /// Each of `shapes` (`exact_shape_values`) with its identity, its
    /// object's address, as Python's `id` tells one from another, and the
    /// values, which the caller holds for as long as it uses the addresses,
    /// so that no other object takes one of them.
    #[allow(clippy::type_complexity)]
    fn identified_shapes<'py>(
        shapes: &Bound<'py, PyAny>,
        what: &str,
    ) -> PyResult<(Vec<(usize, Read)>, Vec<Bound<'py, PyAny>>)> {
        let (read, values) = exact_shape_values(shapes, what)?;
        let identified = values
            .iter()
            .map(|value| value.as_ptr() as usize)
            .zip(read)
            .collect();
        Ok((identified, values))
    }

    /// Identified shapes, borrowed, with their identities.
    fn identified(read: &[(usize, Read)]) -> Vec<(usize, spacing::Shape<'_>)> {
        read.iter()
            .map(|(id, r)| {
                (
                    *id,
                    spacing::Shape {
                        layer: &r.layer,
                        rect: r.rect,
                        net: &r.net,
                    },
                )
            })
            .collect()
    }

    /// A facing-gap check's refusal as connectivity.py raised it: the
    /// rules' error, a `Rect`'s past 64 bits or empty, KLayout's TypeError,
    /// or the error of the caller's question.
    fn gap_refusal(py: Python<'_>, tech: &Tech, refusal: ::connectivity::Refusal<PyErr>) -> PyErr {
        use ::connectivity::Refusal;
        match refusal {
            Refusal::Rules(error) => tech.fail(py, error),
            Refusal::Grown => past_64_bits(),
            Refusal::Emptied(empty) => emptied(empty),
            Refusal::Edge(value) => edge_past_64_bits(value),
            Refusal::KLayout(words) => PyTypeError::new_err(words),
            Refusal::Asked(error) => error,
        }
    }

    /// The notches, gaps and corner meetings of one net's metal among
    /// `shapes` (`connectivity::notch_sites`), of the nets that `among`
    /// holds where it isn't None, asked by Python's `in` as each of their
    /// shapes is met, of a tuple of equal strs, not the shapes' own: each
    /// site's words, layer and net, equal strs too, the two shapes that face
    /// across a gap, the values given, and the two corners of a meeting,
    /// each pair empty where the other is given.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn connectivity_notch_sites<'py>(
        py: Python<'py>,
        tech: &Bound<'py, Tech>,
        shapes: &Bound<'py, PyAny>,
        among: &Bound<'py, PyAny>,
    ) -> PyResult<
        Vec<(
            String,
            String,
            String,
            Bound<'py, PyTuple>,
            Bound<'py, PyTuple>,
        )>,
    > {
        let (read, values) = exact_shape_values(shapes, "shapes")?;
        let mut asked = |layer: &str, net: &str| -> PyResult<bool> { among.contains((layer, net)) };
        let question: Option<::connectivity::Among<'_, PyErr>> = if among.is_none() {
            None
        } else {
            Some(&mut asked)
        };
        let tech = tech.get();
        let found = ::connectivity::notch_sites(&self::shapes(&read), &tech.tech, question)
            .map_err(|refusal| gap_refusal(py, tech, refusal))?;
        found
            .into_iter()
            .map(|site| {
                let pair = match site.shapes {
                    Some((a, b)) => PyTuple::new(py, [&values[a], &values[b]])?,
                    None => PyTuple::empty(py),
                };
                let points = match site.points {
                    Some((first, second)) => PyTuple::new(py, [first, second])?,
                    None => PyTuple::empty(py),
                };
                Ok((
                    site.problem.message,
                    site.layer.to_owned(),
                    site.net.to_owned(),
                    pair,
                    points,
                ))
            })
            .collect()
    }

    /// The shapes of `shapes` narrower than their layer's least width,
    /// where their net's metal among `metal` holds them in no band as wide
    /// (`connectivity::narrow`), `metal` read first, as the Python read it.
    #[pyfunction]
    fn connectivity_narrow(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        shapes: &Bound<'_, PyAny>,
        metal: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(&'static str, String)>> {
        let (metal, _metal_values) = exact_shape_values(metal, "metal")?;
        let (read, _values) = exact_shape_values(shapes, "shapes")?;
        let tech = tech.get();
        let found = ::connectivity::narrow::<PyErr>(
            &self::shapes(&read),
            &self::shapes(&metal),
            &tech.tech,
        )
        .map_err(|refusal| gap_refusal(py, tech, refusal))?;
        Ok(problems_out(found))
    }

    /// The shapes of `shapes` nearer another net's of `metal` than the
    /// layout draws two nets' metal apart (`connectivity::unspaced`),
    /// `metal` read first, as the Python read it, each shape by its
    /// identity, its object held while the check runs; `least`, where it
    /// isn't None, asked as the Python asked it, `least and least(a, b,
    /// layer)`, by its truth and its answer's, given equal strs, not the
    /// shapes' own objects.
    #[pyfunction]
    fn connectivity_unspaced(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        shapes: &Bound<'_, PyAny>,
        metal: &Bound<'_, PyAny>,
        least: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(&'static str, String)>> {
        // The values held until the check ends, as their addresses are the
        // shapes' identities.
        let (metal, _metal_values) = identified_shapes(metal, "metal")?;
        let (read, _values) = identified_shapes(shapes, "shapes")?;
        let mut asked = |a: &str, b: &str, layer: &str| -> PyResult<bool> {
            if !least.is_truthy()? {
                return Ok(false);
            }
            least.call1((a, b, layer))?.is_truthy()
        };
        let question: Option<::connectivity::Least<'_, PyErr>> = if least.is_none() {
            None
        } else {
            Some(&mut asked)
        };
        let tech = tech.get();
        let found = ::connectivity::unspaced(
            &identified(&read),
            &identified(&metal),
            &tech.tech,
            question,
        )
        .map_err(|refusal| gap_refusal(py, tech, refusal))?;
        Ok(problems_out(found))
    }

    /// `value`, exactly an int of 64 bits: any other value a TypeError that
    /// names its type, in the words of `type_error` before it where given
    /// and else "{what} must be an int, not", and one past 64 bits an
    /// OverflowError that `what` names. The one such helper of the
    /// extension's, which the fill's exclusion and the devices' pieces
    /// share.
    fn exact_length(
        value: &Bound<'_, PyAny>,
        what: &str,
        type_error: Option<&str>,
    ) -> PyResult<i64> {
        if !value.is_exact_instance_of::<PyInt>() {
            let words = match type_error {
                Some(words) => words.to_owned(),
                None => format!("{what} must be an int, not"),
            };
            return Err(PyTypeError::new_err(format!(
                "{words} {}",
                type_name(value)?
            )));
        }
        value.extract::<i64>().map_err(|_| {
            PyOverflowError::new_err(format!(
                "{what} is {value}, past the 64 bits of a length in nm"
            ))
        })
    }

    /// `value`, exactly a `Rect`: any other value a TypeError that names its
    /// type and `what` it must be.
    fn exact_rect(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Rect> {
        if !value.is_exact_instance_of::<PyRect>() {
            return Err(PyTypeError::new_err(format!(
                "{what} must be a Rect, not {}",
                type_name(value)?
            )));
        }
        Ok(value.cast::<PyRect>()?.get().rect)
    }

    /// The items of `value`, exactly a list, each read by `item`: any other
    /// value a TypeError that names its type and `what` it must be.
    fn exact_list<T>(
        value: &Bound<'_, PyAny>,
        what: &str,
        mut item: impl FnMut(&Bound<'_, PyAny>) -> PyResult<T>,
    ) -> PyResult<Vec<T>> {
        if !value.is_exact_instance_of::<PyList>() {
            return Err(PyTypeError::new_err(format!(
                "{what} must be a list, not {}",
                type_name(value)?
            )));
        }
        value.try_iter()?.map(|found| item(&found?)).collect()
    }

    /// The fields of `value`, exactly a tuple of `fields` items: any other
    /// value a TypeError that names its type, or its length, and `what` it
    /// must be.
    fn exact_tuple<'py>(
        value: &Bound<'py, PyAny>,
        fields: usize,
        what: &str,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        if !value.is_exact_instance_of::<PyTuple>() {
            return Err(PyTypeError::new_err(format!(
                "{what}, not {}",
                type_name(value)?
            )));
        }
        let tuple = value.cast::<PyTuple>()?;
        if tuple.len() != fields {
            return Err(PyTypeError::new_err(format!(
                "{what}, not a tuple of {} items",
                tuple.len()
            )));
        }
        Ok(tuple.iter().collect())
    }

    // relaxed_rules.py's room (`relaxed_room`), which G13's passes, Python
    // still, call: a `Room` read once into a `RelaxedRoom`, which
    // `Room.__post_init__` makes, taking exactly the types that the
    // dataclass states, each refused otherwise with a TypeError that names
    // its type, calling nothing of it; and `_Near`'s index (`RelaxedNear`),
    // which keeps the Python shapes that it is given, so that what it gives
    // back are those, as `_Near` gave them. Their readers are in
    // `relaxed_room_reading`.

    /// relaxed_rules.py's `Room`, read once: its rules and what it holds.
    #[pyclass(frozen)]
    struct RelaxedRoom {
        tech: Py<Tech>,
        room: ::relaxed_room::Room,
    }

    impl RelaxedRoom {
        /// Python's error for `failure`, as relaxed_rules.py raised it.
        fn failed(&self, py: Python<'_>, failure: ::relaxed_room::Failure) -> PyErr {
            relaxed_failed(py, self.tech.get(), failure)
        }

        fn check<T>(
            &self,
            py: Python<'_>,
            found: Result<T, ::relaxed_room::Failure>,
        ) -> PyResult<T> {
            found.map_err(|failure| self.failed(py, failure))
        }
    }

    #[pymethods]
    impl RelaxedRoom {
        /// `tech` the room's rules, exactly a tech.py `Tech`, whose extension
        /// (`_core`) and `least_rows` it reads; the rest the `Room`'s
        /// fields: `bbox` a `Rect`;
        /// `pins` a list or a tuple of `Pin`s; `abutting` a frozenset, a set,
        /// a list or a tuple of strs, the sides' names; `allowed` a dict of
        /// str to a list or a tuple of `Shape`s; `separations` a dict of a
        /// tuple of three strs to an int; `keep_off` a list or a tuple of
        /// `KeepOff`s; `capacitor_bases` a dict of a tuple of a str and a
        /// `Rect` to an int; `least_spaces` a list or a tuple of
        /// `LeastSpaces`; `deck_plates` a list or a tuple of `DeckPlate`s;
        /// and `plate_metal` a list or a tuple of `Shape`s; each exactly its
        /// type.
        #[new]
        #[allow(clippy::too_many_arguments)]
        fn new(
            tech: &Bound<'_, PyAny>,
            bbox: &Bound<'_, PyAny>,
            pins: &Bound<'_, PyAny>,
            abutting: &Bound<'_, PyAny>,
            allowed: &Bound<'_, PyAny>,
            separations: &Bound<'_, PyAny>,
            keep_off: &Bound<'_, PyAny>,
            capacitor_bases: &Bound<'_, PyAny>,
            least_spaces: &Bound<'_, PyAny>,
            deck_plates: &Bound<'_, PyAny>,
            plate_metal: &Bound<'_, PyAny>,
        ) -> PyResult<Self> {
            use relaxed_room_reading as read;
            let (tech, least_rows) = read::tech(tech)?;
            let room = ::relaxed_room::Room {
                bbox: exact_rect(bbox, "box")?,
                least: least(&least_rows)?,
                pins: read::pins(pins)?,
                abutting: read::sides(abutting)?,
                allowed: read::allowed(allowed)?,
                separations: read::separations(separations)?,
                keep_off: read::keep_off(keep_off)?,
                capacitor_bases: ::relaxed_room::Bases::new(read::bases(capacitor_bases)?),
                least_spaces: read::least_spaces(least_spaces)?,
                deck_plates: read::plates(deck_plates)?,
                plate_metal: read::shapes(plate_metal, "plate_metal")?,
            };
            Ok(RelaxedRoom { tech, room })
        }
    }

    /// relaxed_rules.py's `_Near`: its index (`relaxed_room::Near`) and the
    /// shapes that it was given, each exactly a `Shape`, which it gives back.
    #[pyclass]
    struct RelaxedNear {
        near: ::relaxed_room::Near,
        objects: Py<PyList>,
    }

    #[pymethods]
    impl RelaxedNear {
        /// The index of `shapes`, any iterable of `Shape`s, in their order.
        #[new]
        #[pyo3(signature = (shapes = None))]
        fn new(py: Python<'_>, shapes: Option<&Bound<'_, PyAny>>) -> PyResult<Self> {
            let mut near = RelaxedNear {
                near: ::relaxed_room::Near::new(),
                objects: PyList::empty(py).unbind(),
            };
            if let Some(shapes) = shapes {
                for shape in shapes.try_iter()? {
                    near.add(&shape?)?;
                }
            }
            Ok(near)
        }

        /// Adds `shape`, exactly a `Shape`.
        fn add(&mut self, shape: &Bound<'_, PyAny>) -> PyResult<()> {
            self.near
                .add(relaxed_room_reading::shape(shape, "_Near's shapes")?);
            self.objects.bind(shape.py()).append(shape)
        }

        /// The indices of the shapes on `layers`, a list or a tuple of strs,
        /// that may stand within `reach`, an int, of `rect`, in the order of
        /// adding.
        fn indices(
            &self,
            layers: &Bound<'_, PyAny>,
            rect: &Bound<'_, PyAny>,
            reach: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<usize>> {
            let layers = relaxed_room_reading::layers(layers)?;
            let reach = exact_length(reach, "reach", None)?;
            let layers: Vec<&str> = layers.iter().map(String::as_str).collect();
            Ok(self
                .near
                .indices(&layers, &exact_rect(rect, "rect")?, reach))
        }

        /// The shapes, as given, on `layers` that may stand within `reach`
        /// of `rect` (`indices`).
        fn near(
            &self,
            py: Python<'_>,
            layers: &Bound<'_, PyAny>,
            rect: &Bound<'_, PyAny>,
            reach: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<Py<PyAny>>> {
            let objects = self.objects.bind(py);
            self.indices(layers, rect, reach)?
                .into_iter()
                .map(|i| Ok(objects.get_item(i)?.unbind()))
                .collect()
        }

        /// The shapes as given, in the order of adding: the index's own
        /// list, which adding appends to.
        #[getter]
        fn shapes(&self, py: Python<'_>) -> Py<PyList> {
            self.objects.clone_ref(py)
        }
    }

    /// How far from an addition on `layer`, a str, a shape can stop it,
    /// past `clearance`, an int (`relaxed_room::reach`).
    #[pyfunction]
    fn relaxed_reach(
        py: Python<'_>,
        room: &Bound<'_, RelaxedRoom>,
        layer: &Bound<'_, PyAny>,
        clearance: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyInt>> {
        let layer = exact_text(layer, "layer")?;
        let clearance = exact_length(clearance, "clearance", None)?;
        let room = room.get();
        let tech = &room.tech.get().tech;
        let reach = room.check(
            py,
            ::relaxed_room::reach(tech, &room.room, &layer, clearance.into()),
        )?;
        Ok(wide_int(py, reach).unbind())
    }

    /// The space at which the layout draws nets `a`'s and `b`'s metal apart
    /// on `layer`, each exactly a str (`relaxed_room::drawn_space`).
    #[pyfunction]
    fn relaxed_drawn_space(
        py: Python<'_>,
        room: &Bound<'_, RelaxedRoom>,
        layer: &Bound<'_, PyAny>,
        a: &Bound<'_, PyAny>,
        b: &Bound<'_, PyAny>,
    ) -> PyResult<i64> {
        let layer = exact_text(layer, "layer")?;
        let a = exact_text(a, "a")?;
        let b = exact_text(b, "b")?;
        let room = room.get();
        let tech = &room.tech.get().tech;
        room.check(
            py,
            ::relaxed_room::drawn_space(tech, &room.room, &layer, &a, &b),
        )
    }

    /// What stops `strips`, a list or a tuple of `Rect`s, beside `line`, a
    /// `Shape`, among `near`, past `clearance`, an int, "" if nothing does
    /// (`relaxed_room::blocker`).
    #[pyfunction]
    fn relaxed_blocker(
        py: Python<'_>,
        room: &Bound<'_, RelaxedRoom>,
        line: &Bound<'_, PyAny>,
        strips: &Bound<'_, PyAny>,
        near: PyRef<'_, RelaxedNear>,
        clearance: &Bound<'_, PyAny>,
        same_net: bool,
    ) -> PyResult<String> {
        let line = exact_shape(line, "line")?;
        let clearance = exact_length(clearance, "clearance", None)?;
        let strips = relaxed_room_reading::rects(strips, "strips")?;
        let room = room.get();
        let tech = &room.tech.get().tech;
        let metal = ::relaxed_room::Metal {
            layer: &line.layer,
            rect: line.rect,
            net: &line.net,
        };
        room.check(
            py,
            ::relaxed_room::blocker(
                tech,
                &room.room,
                metal,
                &strips,
                &near.near,
                clearance.into(),
                same_net,
            ),
        )
    }

    /// The additions of `added`, a list or a tuple of `Shape`s, by their
    /// places, that break a MIM capacitor's space on the geometry that G13
    /// leaves (`relaxed_room::plate_breaks`).
    #[pyfunction]
    fn relaxed_plate_breaks(
        py: Python<'_>,
        room: &Bound<'_, RelaxedRoom>,
        added: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<usize>> {
        let read: Vec<Read> = listed(added, "added")?
            .iter()
            .map(|shape| exact_shape(shape, "added"))
            .collect::<PyResult<_>>()?;
        let metal: Vec<::relaxed_room::Metal<'_>> = read
            .iter()
            .map(|s| ::relaxed_room::Metal {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
            })
            .collect();
        let room = room.get();
        let tech = &room.tech.get().tech;
        room.check(py, ::relaxed_room::plate_breaks(tech, &room.room, &metal))
    }

    /// The readers of the room's bindings, each of a value that the
    /// dataclass states exactly, a TypeError that names its type otherwise.
    mod relaxed_room_reading {
        use super::*;
        use pyo3::types::{PyFrozenSet, PySet};

        /// tech.py's `Tech`, relaxed_rules.py's `KeepOff`, statements.py's
        /// `LeastSpaces` and spacing.py's `DeckPlate`, which the room takes
        /// exactly.
        static TECH: PyOnceLock<Py<PyType>> = PyOnceLock::new();
        static KEEP_OFF: PyOnceLock<Py<PyType>> = PyOnceLock::new();
        static LEAST_SPACES: PyOnceLock<Py<PyType>> = PyOnceLock::new();
        static DECK_PLATE: PyOnceLock<Py<PyType>> = PyOnceLock::new();

        /// `value`, exactly a tech.py `Tech`: its extension's rules and its
        /// `least_rows`, else a TypeError that names its type by the type's
        /// own name, which no metaclass answers for.
        pub(super) fn tech<'py>(
            value: &Bound<'py, PyAny>,
        ) -> PyResult<(Py<super::Tech>, Bound<'py, PyAny>)> {
            let py = value.py();
            if !value
                .get_type()
                .is(TECH.import(py, "ledare.layout.tech", "Tech")?)
            {
                return Err(PyTypeError::new_err(format!(
                    "tech must be a Tech, not {}",
                    type_name(value)?
                )));
            }
            let core = value
                .getattr(intern!(py, "_core"))?
                .cast_into::<super::Tech>()?
                .unbind();
            Ok((core, value.getattr(intern!(py, "least_rows"))?))
        }

        /// A shape read, the room's own, a relaxed strip where `relaxed_strip`.
        pub(super) fn owned(read: &Read, relaxed_strip: bool) -> ::relaxed_room::Kept {
            ::relaxed_room::Kept {
                layer: read.layer.to_string(),
                rect: read.rect,
                net: read.net.to_string(),
                relaxed_strip,
            }
        }

        /// `shape`, exactly a `Shape`, the room's own.
        pub(super) fn shape(
            shape: &Bound<'_, PyAny>,
            what: &str,
        ) -> PyResult<::relaxed_room::Kept> {
            let read = exact_shape(shape, what)?;
            Ok(owned(&read, shape.cast::<PyShape>()?.get().relaxed_strip))
        }

        /// `value`, a list or a tuple of `Shape`s, or a cell's `Shapes`.
        pub(super) fn shapes(
            value: &Bound<'_, PyAny>,
            what: &str,
        ) -> PyResult<Vec<::relaxed_room::Kept>> {
            let items = match cells::shape_items(value) {
                Some(items) => items,
                None => listed(value, what)?,
            };
            items.iter().map(|item| shape(item, what)).collect()
        }

        /// `value`, a list or a tuple of `Pin`s, or a cell's `Pins`.
        pub(super) fn pins(value: &Bound<'_, PyAny>) -> PyResult<Vec<::relaxed_room::Kept>> {
            let items = match cells::pin_items(value) {
                Some(items) => items,
                None => listed(value, "pins")?,
            };
            items
                .iter()
                .map(|pin| Ok(owned(&exact_pin(pin, "pins")?, false)))
                .collect()
        }

        /// `value`, a list or a tuple of `Rect`s.
        pub(super) fn rects(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<Rect>> {
            listed(value, what)?
                .iter()
                .map(|rect| exact_rect(rect, what))
                .collect()
        }

        /// `value`, a list or a tuple of strs, a query's layers.
        pub(super) fn layers(value: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
            listed(value, "layers")?
                .iter()
                .map(|layer| exact_text(layer, "a layer"))
                .collect()
        }

        /// The side that `name` names, None for any other str, which no
        /// side is (abutment.py's `SIDES`).
        fn side(name: &str) -> Option<geometry::Side> {
            match name {
                "top" => Some(geometry::Side::Top),
                "bottom" => Some(geometry::Side::Bottom),
                "left" => Some(geometry::Side::Left),
                "right" => Some(geometry::Side::Right),
                _ => None,
            }
        }

        /// `value`, a frozenset, a set, a list or a tuple of strs: the sides
        /// that they name, each once.
        pub(super) fn sides(value: &Bound<'_, PyAny>) -> PyResult<Vec<geometry::Side>> {
            let collection = value.is_exact_instance_of::<PyFrozenSet>()
                || value.is_exact_instance_of::<PySet>()
                || value.is_exact_instance_of::<PyList>()
                || value.is_exact_instance_of::<PyTuple>();
            if !collection {
                return Err(PyTypeError::new_err(format!(
                    "abutting must be a frozenset, a set, a list or a tuple of strs, not {}",
                    type_name(value)?
                )));
            }
            let mut found = Vec::new();
            for name in value.try_iter()? {
                let name = exact_text(&name?, "an abutting side")?;
                if let Some(side) = side(&name)
                    && !found.contains(&side)
                {
                    found.push(side);
                }
            }
            Ok(found)
        }

        /// `value`, a dict: its items, each key and value as given.
        fn items<'py>(
            value: &Bound<'py, PyAny>,
            what: &str,
        ) -> PyResult<Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)>> {
            if !value.is_exact_instance_of::<PyDict>() {
                return Err(PyTypeError::new_err(format!(
                    "{what}, not {}",
                    type_name(value)?
                )));
            }
            Ok(value.cast::<PyDict>()?.iter().collect())
        }

        /// `value`, a dict of str to a list or a tuple of `Shape`s: each
        /// side's shapes, a str that names no side left out.
        pub(super) fn allowed(
            value: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<(geometry::Side, Vec<::relaxed_room::Kept>)>> {
            let mut found = Vec::new();
            for (key, shapes) in items(value, "allowed must be a dict of str to Shapes")? {
                let name = exact_text(&key, "allowed's side")?;
                let read = self::shapes(&shapes, "allowed's shapes")?;
                if let Some(side) = side(&name) {
                    found.push((side, read));
                }
            }
            Ok(found)
        }

        /// A separation that a spacing statement keeps: its two nets, sorted,
        /// its layer, and the distance.
        type Separation = ((String, String, String), i64);

        /// `value`, a dict of a tuple of three strs to an int.
        pub(super) fn separations(value: &Bound<'_, PyAny>) -> PyResult<Vec<Separation>> {
            const WHAT: &str = "separations' keys must be tuples of two nets and a layer";
            items(
                value,
                "separations must be a dict of tuples of strs to ints",
            )?
            .iter()
            .map(|(key, nm)| {
                let fields = exact_tuple(key, 3, WHAT)?;
                Ok((
                    (
                        exact_text(&fields[0], "a separation's net")?,
                        exact_text(&fields[1], "a separation's net")?,
                        exact_text(&fields[2], "a separation's layer")?,
                    ),
                    exact_length(nm, "a separation", None)?,
                ))
            })
            .collect()
        }

        /// `value`, a dict of a tuple of a str and a `Rect` to an int.
        pub(super) fn bases(value: &Bound<'_, PyAny>) -> PyResult<Vec<((String, Rect), i64)>> {
            const WHAT: &str = "capacitor_bases' keys must be tuples of a layer and a Rect";
            items(
                value,
                "capacitor_bases must be a dict of tuples of a str and a Rect to ints",
            )?
            .iter()
            .map(|(key, nm)| {
                let fields = exact_tuple(key, 2, WHAT)?;
                Ok((
                    (
                        exact_text(&fields[0], "a capacitor base's layer")?,
                        exact_rect(&fields[1], "a capacitor base's rectangle")?,
                    ),
                    exact_length(nm, "a capacitor base's space", None)?,
                ))
            })
            .collect()
        }

        /// `value` exactly an instance of the class `name` of `module`, else
        /// a TypeError that names its type.
        pub(super) fn instance<'py>(
            value: &Bound<'py, PyAny>,
            class: &'static PyOnceLock<Py<PyType>>,
            module: &str,
            name: &str,
            what: &str,
        ) -> PyResult<()> {
            let py = value.py();
            let class = class.import(py, module, name)?;
            if !value.get_type().is(class) {
                return Err(PyTypeError::new_err(format!(
                    "{what} must be {name}s, not {}",
                    type_name(value)?
                )));
            }
            Ok(())
        }

        /// A tuple of strs, exactly.
        pub(super) fn strs(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<String>> {
            if !value.is_exact_instance_of::<PyTuple>() {
                return Err(PyTypeError::new_err(format!(
                    "{what} must be a tuple of strs, not {}",
                    type_name(value)?
                )));
            }
            value
                .try_iter()?
                .map(|item| exact_text(&item?, what))
                .collect()
        }

        /// `value`, a list or a tuple of `KeepOff`s: each its gate, a `Rect`,
        /// and its nets, a frozenset of strs.
        pub(super) fn keep_off(value: &Bound<'_, PyAny>) -> PyResult<Vec<::relaxed_room::KeepOff>> {
            let py = value.py();
            listed(value, "keep_off")?
                .iter()
                .map(|gate| {
                    instance(
                        gate,
                        &KEEP_OFF,
                        "ledare.layout.relaxed_rules",
                        "KeepOff",
                        "keep_off",
                    )?;
                    let rect = exact_rect(&gate.getattr(intern!(py, "rect"))?, "a KeepOff's rect")?;
                    let nets = gate.getattr(intern!(py, "nets"))?;
                    if !nets.is_exact_instance_of::<PyFrozenSet>() {
                        return Err(PyTypeError::new_err(format!(
                            "a KeepOff's nets must be a frozenset of strs, not {}",
                            type_name(&nets)?
                        )));
                    }
                    let nets = nets
                        .try_iter()?
                        .map(|net| exact_text(&net?, "a KeepOff's net"))
                        .collect::<PyResult<_>>()?;
                    Ok(::relaxed_room::KeepOff { rect, nets })
                })
                .collect()
        }

        /// `value`, a list or a tuple of `LeastSpaces`: each its nets and its
        /// layers, tuples of strs, and its reason, a str, as the crate
        /// `statements`' `Relaxation` holds one.
        pub(super) fn least_spaces(
            value: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<statements::Relaxation>> {
            let py = value.py();
            listed(value, "least_spaces")?
                .iter()
                .map(|statement| {
                    instance(
                        statement,
                        &LEAST_SPACES,
                        "ledare.layout.statements",
                        "LeastSpaces",
                        "least_spaces",
                    )?;
                    Ok(statements::Relaxation {
                        kind: statements::Relaxed::LeastSpaces,
                        nets: strs(
                            &statement.getattr(intern!(py, "nets"))?,
                            "a statement's nets",
                        )?,
                        layers: strs(
                            &statement.getattr(intern!(py, "layers"))?,
                            "a statement's layers",
                        )?,
                        why: exact_text(
                            &statement.getattr(intern!(py, "why"))?,
                            "a statement's why",
                        )?,
                        at: Vec::new(),
                    })
                })
                .collect()
        }

        /// `value`, a list or a tuple of `DeckPlate`s: each its layer, a
        /// str, its space, an int, and its parts, a tuple of tuples of two
        /// `Rect`s, a part and its reach.
        pub(super) fn plates(value: &Bound<'_, PyAny>) -> PyResult<Vec<::relaxed_room::Plate>> {
            const WHAT: &str = "a DeckPlate's parts must be tuples of a part and its reach";
            let py = value.py();
            listed(value, "deck_plates")?
                .iter()
                .map(|plate| {
                    instance(
                        plate,
                        &DECK_PLATE,
                        "ledare.layout.spacing",
                        "DeckPlate",
                        "deck_plates",
                    )?;
                    let layer =
                        exact_text(&plate.getattr(intern!(py, "layer"))?, "a plate's layer")?;
                    let space = exact_length(
                        &plate.getattr(intern!(py, "space"))?,
                        "a plate's space",
                        None,
                    )?;
                    let parts = plate.getattr(intern!(py, "parts"))?;
                    if !parts.is_exact_instance_of::<PyTuple>() {
                        return Err(PyTypeError::new_err(format!(
                            "a DeckPlate's parts must be a tuple, not {}",
                            type_name(&parts)?
                        )));
                    }
                    let parts = parts
                        .try_iter()?
                        .map(|part| {
                            let fields = exact_tuple(&part?, 2, WHAT)?;
                            Ok((
                                exact_rect(&fields[0], "a plate's part")?,
                                exact_rect(&fields[1], "a plate's reach")?,
                            ))
                        })
                        .collect::<PyResult<_>>()?;
                    Ok(::relaxed_room::Plate {
                        layer,
                        space,
                        parts,
                    })
                })
                .collect()
        }
    }

    /// Python's error for `failure` on `tech`'s rules, as relaxed_rules.py
    /// raised it.
    fn relaxed_failed(py: Python<'_>, tech: &Tech, failure: ::relaxed_room::Failure) -> PyErr {
        match failure {
            ::relaxed_room::Failure::Tech(error) => tech.fail(py, error),
            ::relaxed_room::Failure::Empty(empty) => emptied(empty),
            ::relaxed_room::Failure::Past64Bits => past_64_bits(),
            ::relaxed_room::Failure::Edge(value) => edge_past_64_bits(value),
            ::relaxed_room::Failure::TooLarge => {
                PyOverflowError::new_err("Python int too large to convert to C long")
            }
        }
    }

    // relaxed_rules.py's width pass (`relaxed_widths`), on the room's
    // bindings: each taking exactly the types that the module states, each
    // refused otherwise with a TypeError that names its type, calling
    // nothing of it. A line comes back by its place among the shapes given,
    // which the module maps to its own. Their readers are in
    // `relaxed_widths_reading`.

    /// The least-width lines among `shapes`, a list or a tuple of `Shape`s,
    /// by their places, on `tech`'s rules (`relaxed_widths::least_width_lines`).
    #[pyfunction]
    fn relaxed_least_width_lines(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        shapes: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<usize>> {
        let read = relaxed_widths_reading::drawn(shapes, "shapes")?;
        let shapes: Vec<::joined::Shape> = read.into_iter().map(|d| d.shape).collect();
        let tech = tech.get();
        ::relaxed_widths::least_width_lines(&tech.tech, &shapes)
            .map_err(|failure| relaxed_failed(py, tech, failure))
    }

    /// Each widening of the width pass (`relaxed_widths::widen_lines`), the
    /// line by its place among `originals`, its strips, its increase and
    /// whether only a stretch had room; and why each line not widened by the
    /// whole figure isn't, the line by its place there. `originals` and
    /// `obstacles` lists or tuples of `Shape`s, `images` a dict of str to
    /// str, `matched` a frozenset, a set, a list or a tuple of strs, and
    /// `least_widths` a list or a tuple of `LeastWidths`.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn relaxed_widen(
        py: Python<'_>,
        room: &Bound<'_, RelaxedRoom>,
        originals: &Bound<'_, PyAny>,
        obstacles: &Bound<'_, PyAny>,
        images: &Bound<'_, PyAny>,
        matched: &Bound<'_, PyAny>,
        least_widths: &Bound<'_, PyAny>,
    ) -> PyResult<(
        Vec<(usize, Vec<Py<PyRect>>, i64, bool)>,
        Vec<(usize, String)>,
    )> {
        use relaxed_widths_reading as read;
        let originals = read::drawn(originals, "originals")?;
        let obstacles = relaxed_room_reading::shapes(obstacles, "obstacles")?;
        let images = read::images(images)?;
        let matched = read::nets(matched)?;
        let least_widths = read::least_widths(least_widths)?;
        let room = room.get();
        let tech = &room.tech.get().tech;
        let found = room.check(
            py,
            ::relaxed_widths::widen_lines(
                tech,
                &room.room,
                &originals,
                &obstacles,
                &images,
                &matched,
                &least_widths,
            ),
        )?;
        let widened = found
            .widened
            .into_iter()
            .map(|w| {
                let strips = w
                    .strips
                    .into_iter()
                    .map(|r| Py::new(py, PyRect::value(py, r)?))
                    .collect::<PyResult<_>>()?;
                Ok((w.line, strips, w.nm, w.partial))
            })
            .collect::<PyResult<_>>()?;
        Ok((widened, found.outcomes))
    }

    /// Whether `line`, a `Shape`, has room for the whole relaxed figure among
    /// `near`, its rules `tech`'s and the room's its own
    /// (`relaxed_widths::full_width_room`).
    #[pyfunction]
    fn relaxed_full_width_room(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        room: &Bound<'_, RelaxedRoom>,
        line: &Bound<'_, PyAny>,
        near: PyRef<'_, RelaxedNear>,
    ) -> PyResult<bool> {
        let line = relaxed_widths_reading::one(line, "line")?;
        let tech = tech.get();
        let room = room.get();
        ::relaxed_widths::full_width_room(
            &tech.tech,
            &room.tech.get().tech,
            &room.room,
            &line.shape,
            &near.near,
        )
        .map_err(|failure| relaxed_failed(py, tech, failure))
    }

    /// G13's check of the finished cell's lines (`relaxed_widths::
    /// room_findings`): each finding, its line by its place among `lines`, a
    /// list or a tuple of `Shape`s, its figure, the width drawn, what
    /// explains it (0 nothing, 1 a statement, 2 the pass's outcome) and its
    /// words. `widened` a list of tuples of a `Shape`, an int and a bool,
    /// each widening's line, increase and partiality; `outcomes` a list of
    /// tuples of a `Shape` and a str; `least_widths` a list or a tuple of
    /// `LeastWidths`.
    #[pyfunction]
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn relaxed_room_findings(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        room: &Bound<'_, RelaxedRoom>,
        lines: &Bound<'_, PyAny>,
        widened: &Bound<'_, PyAny>,
        outcomes: &Bound<'_, PyAny>,
        near: PyRef<'_, RelaxedNear>,
        least_widths: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(usize, i64, i64, u8, String)>> {
        use relaxed_widths_reading as read;
        let lines = read::drawn(lines, "lines")?;
        let widened = read::widened(widened)?;
        let outcomes = read::outcomes(outcomes)?;
        let least_widths = read::least_widths(least_widths)?;
        let tech = tech.get();
        let room = room.get();
        let found = ::relaxed_widths::room_findings(
            &tech.tech,
            &room.tech.get().tech,
            &room.room,
            &lines,
            &widened,
            &outcomes,
            &near.near,
            &least_widths,
        )
        .map_err(|failure| relaxed_failed(py, tech, failure))?;
        Ok(found
            .into_iter()
            .map(|f| {
                let (kind, words) = match f.explained {
                    ::relaxed_widths::Explained::Unexplained => (0, String::new()),
                    ::relaxed_widths::Explained::Stated(why) => (1, why),
                    ::relaxed_widths::Explained::Outcome(why) => (2, why),
                };
                (f.line, f.target, f.drawn, kind, words)
            })
            .collect())
    }

    /// The readers of the width pass's bindings, each of a value that the
    /// module states exactly, a TypeError that names its type otherwise.
    mod relaxed_widths_reading {
        use super::*;
        use pyo3::types::{PyFrozenSet, PySet};
        use std::collections::{HashMap, HashSet};

        /// statements.py's `LeastWidths`, which the pass takes exactly.
        static LEAST_WIDTHS: PyOnceLock<Py<PyType>> = PyOnceLock::new();

        /// `shape`, exactly a `Shape`, as the pass reads it: as Python's
        /// compares, with its source and its scope.
        pub(super) fn one(
            shape: &Bound<'_, PyAny>,
            what: &str,
        ) -> PyResult<::relaxed_widths::Drawn> {
            let Ok(cast) = shape.cast::<PyShape>() else {
                return Err(PyTypeError::new_err(format!(
                    "{what} must be Shapes, not {}",
                    type_name(shape)?
                )));
            };
            let held = cast.get();
            let py = shape.py();
            Ok(::relaxed_widths::Drawn {
                shape: ::joined::Shape {
                    layer: unicode_text(held.layer.bind(py))?,
                    rect: held.rect.get().rect,
                    net: unicode_text(held.net.bind(py))?,
                    relaxed_strip: held.relaxed_strip,
                },
                source: held.source,
                scope: unicode_text(held.scope.bind(py))?,
            })
        }

        /// `value`, a list or a tuple of `Shape`s.
        pub(super) fn drawn(
            value: &Bound<'_, PyAny>,
            what: &str,
        ) -> PyResult<Vec<::relaxed_widths::Drawn>> {
            listed(value, what)?
                .iter()
                .map(|shape| one(shape, what))
                .collect()
        }

        /// `value`, a dict of str to str: a schematic's nets' mirror images.
        pub(super) fn images(value: &Bound<'_, PyAny>) -> PyResult<HashMap<String, String>> {
            Ok(exact_items(
                value,
                "net_images must be a dict of str to str",
                |_, image| exact_text(image, "a net's image"),
            )?
            .into_iter()
            .collect())
        }

        /// `value`, a frozenset, a set, a list or a tuple of strs.
        pub(super) fn nets(value: &Bound<'_, PyAny>) -> PyResult<HashSet<String>> {
            let collection = value.is_exact_instance_of::<PyFrozenSet>()
                || value.is_exact_instance_of::<PySet>()
                || value.is_exact_instance_of::<PyList>()
                || value.is_exact_instance_of::<PyTuple>();
            if !collection {
                return Err(PyTypeError::new_err(format!(
                    "matched_nets must be a frozenset, a set, a list or a tuple of strs, not {}",
                    type_name(value)?
                )));
            }
            value
                .try_iter()?
                .map(|net| exact_text(&net?, "a matched net"))
                .collect()
        }

        /// `value`, a list or a tuple of `LeastWidths`: each its nets and its
        /// layers, tuples of strs, and its reason, a str.
        pub(super) fn least_widths(
            value: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<statements::Relaxation>> {
            let py = value.py();
            let class = LEAST_WIDTHS.import(py, "ledare.layout.statements", "LeastWidths")?;
            listed(value, "least_widths")?
                .iter()
                .map(|statement| {
                    if !statement.get_type().is(class) {
                        return Err(PyTypeError::new_err(format!(
                            "least_widths must be LeastWidthss, not {}",
                            type_name(statement)?
                        )));
                    }
                    Ok(statements::Relaxation {
                        kind: statements::Relaxed::LeastWidths,
                        nets: relaxed_room_reading::strs(
                            &statement.getattr(intern!(py, "nets"))?,
                            "a statement's nets",
                        )?,
                        layers: relaxed_room_reading::strs(
                            &statement.getattr(intern!(py, "layers"))?,
                            "a statement's layers",
                        )?,
                        why: exact_text(
                            &statement.getattr(intern!(py, "why"))?,
                            "a statement's why",
                        )?,
                        at: Vec::new(),
                    })
                })
                .collect()
        }

        /// `value`, a list of tuples of a `Shape`, an int and a bool: each
        /// widening's line, increase and whether only a stretch had room.
        pub(super) fn widened(
            value: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<(::joined::Shape, i64, bool)>> {
            const WHAT: &str = "widenings must be tuples of a line, an int and a bool";
            exact_list(value, "widenings", |item| {
                let fields = exact_tuple(item, 3, WHAT)?;
                let line = one(&fields[0], "a widening's line")?.shape;
                let nm = exact_length(&fields[1], "a widening's increase", None)?;
                if !fields[2].is_exact_instance_of::<PyBool>() {
                    return Err(PyTypeError::new_err(format!(
                        "a widening's partiality must be a bool, not {}",
                        type_name(&fields[2])?
                    )));
                }
                Ok((line, nm, fields[2].is_truthy()?))
            })
        }

        /// `value`, a list of tuples of a `Shape` and a str: each outcome's
        /// line and reason.
        pub(super) fn outcomes(
            value: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<(::relaxed_widths::Drawn, String)>> {
            const WHAT: &str = "outcomes must be tuples of a line and a reason";
            exact_list(value, "outcomes", |item| {
                let fields = exact_tuple(item, 2, WHAT)?;
                Ok((
                    one(&fields[0], "an outcome's line")?,
                    exact_text(&fields[1], "an outcome's reason")?,
                ))
            })
        }
    }

    // relaxed_rules.py's pads at cuts, but for their rounds
    // (`relaxed_fill`): the landings and their pads, where another drawing
    // draws one, what stops a pad and the same-net fill, each taking exactly
    // the types that the module states, refused otherwise with a TypeError
    // that names its type, calling nothing of it. Their readers are in
    // `relaxed_fill_reading`.

    /// The landings of `cut`, a `Shape`, that the end-pad guideline reads
    /// among `shapes`, a list or a tuple of `Shape`s, on `tech`'s rules: each
    /// its layer, its line and its pad (`relaxed_fill::end_pad_candidates`).
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn relaxed_end_pad_candidates(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        cut: &Bound<'_, PyAny>,
        shapes: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(String, Py<PyRect>, Py<PyRect>)>> {
        let tech = tech.get();
        let reading = ::relaxed_fill::Reading::EndPads;
        let (cut, shapes) = relaxed_fill_reading::landing_shapes(py, tech, reading, cut, shapes)?;
        let shapes = relaxed_fill_reading::metals(&shapes);
        let found = ::relaxed_fill::end_pad_candidates(&tech.tech, cut.metal(), &shapes)
            .map_err(|failure| relaxed_failed(py, tech, failure))?;
        relaxed_fill_reading::landed(py, found)
    }

    /// The landings of `cut` that the relaxed enclosures read among
    /// `shapes`, each its layer, its landing and its pad
    /// (`relaxed_fill::enclosure_candidates`).
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn relaxed_enclosure_candidates(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        cut: &Bound<'_, PyAny>,
        shapes: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(String, Py<PyRect>, Py<PyRect>)>> {
        let tech = tech.get();
        let reading = ::relaxed_fill::Reading::Enclosures;
        let (cut, shapes) = relaxed_fill_reading::landing_shapes(py, tech, reading, cut, shapes)?;
        let shapes = relaxed_fill_reading::metals(&shapes);
        let found = ::relaxed_fill::enclosure_candidates(&tech.tech, cut.metal(), &shapes)
            .map_err(|failure| relaxed_failed(py, tech, failure))?;
        relaxed_fill_reading::landed(py, found)
    }

    /// Whether `metal` is of the metal from which the end-pad reading takes
    /// `line` at `cut`, each a `Rect` (`relaxed_fill::draws_end`).
    #[pyfunction]
    fn relaxed_draws_end(
        metal: &Bound<'_, PyAny>,
        line: &Bound<'_, PyAny>,
        cut: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        Ok(::relaxed_fill::draws_end(
            &exact_rect(metal, "metal")?,
            &exact_rect(line, "line")?,
            &exact_rect(cut, "cut")?,
        ))
    }

    /// The words that the relaxed rules' crates give, each by the name of
    /// relaxed_rules.py's constant that holds them too, which a test holds
    /// equal while both languages hold them.
    #[pyfunction]
    fn relaxed_words() -> Vec<(&'static str, &'static str)> {
        use ::relaxed_caps as caps;
        use ::relaxed_fill as fill;
        use ::relaxed_pads as pads;
        use ::relaxed_widths as widths;
        vec![
            ("PLATE_SPACE", ::relaxed_room::PLATE_SPACE),
            ("STATED", widths::STATED),
            ("UNIT_STATED", widths::UNIT_STATED),
            ("NO_IMAGE", widths::NO_IMAGE),
            ("NO_PARTNER", widths::NO_PARTNER),
            ("IMAGE_BLOCKED", widths::IMAGE_BLOCKED),
            ("GROUP_BLOCKED", widths::GROUP_BLOCKED),
            ("GROUP_SPLIT", widths::GROUP_SPLIT),
            ("AMBIGUOUS", widths::AMBIGUOUS),
            ("CONTESTED", widths::CONTESTED),
            ("STEP", widths::STEP),
            ("PARTIAL", widths::PARTIAL),
            ("COVERED", fill::COVERED),
            ("POLY_TO_COMP", fill::POLY_TO_COMP),
            ("CORNER_NOTCH", fill::CORNER_NOTCH),
            ("NARROW_NOTCH", fill::NARROW_NOTCH),
            ("FILL_NOTCH", fill::FILL_NOTCH),
            ("FILL_NECK", fill::FILL_NECK),
            ("FILL_ROOM", fill::FILL_ROOM),
            ("FILL_COMP", fill::FILL_COMP),
            ("FILL_PLATE", fill::FILL_PLATE),
            ("FILL_PLATE_SPACE", fill::FILL_PLATE_SPACE),
            ("FILL_GATE", fill::FILL_GATE),
            ("FILL_APART", fill::FILL_APART),
            ("ON_PIN", pads::ON_PIN),
            ("IMAGE_PAD_BLOCKED", pads::IMAGE_PAD_BLOCKED),
            ("CONTESTED_PAD", pads::CONTESTED_PAD),
            ("NO_IMAGE_PAD", pads::NO_IMAGE_PAD),
            ("AMBIGUOUS_IMAGE", pads::AMBIGUOUS_IMAGE),
            ("IMAGE_STATED", pads::IMAGE_STATED),
            ("PARTNER_FILL_STATED", pads::PARTNER_FILL_STATED),
            ("NOTCH", pads::NOTCH),
            ("WITH_PAD", pads::WITH_PAD),
            ("UNCOVERED_NOTCH", pads::UNCOVERED_NOTCH),
            ("STATED_FILL", pads::STATED_FILL),
            ("IMAGE_FILL", pads::IMAGE_FILL),
            ("MATCHED_FILL", pads::MATCHED_FILL),
            ("MATCHED_PAD", pads::MATCHED_PAD),
            ("STATED_ENCLOSURES", pads::STATED_ENCLOSURES),
            ("OUTCOME", pads::OUTCOME),
            ("IMAGE_CAP_BLOCKED", caps::IMAGE_CAP_BLOCKED),
            ("NO_IMAGE_CAP", caps::NO_IMAGE_CAP),
            ("CONTESTED_CAP", caps::CONTESTED_CAP),
            ("MATCHED_CAP", caps::MATCHED_CAP),
            ("CAP_NOTCH", caps::CAP_NOTCH),
            ("OTHER_IMPLANT", caps::OTHER_IMPLANT),
            ("STATED_CAPS", caps::STATED_CAPS),
            ("STATED_SPACES", caps::STATED_SPACES),
        ]
    }

    /// relaxed_rules.py's `Landings`, read once, as a cell's finishing reads
    /// it at each of its cuts: `reading`, "end_pads" or "enclosures";
    /// `drawn`, a dict of tuples of a layer and a net to lists or tuples of
    /// tuples of a path and a `Rect`; and `directed`, a bool.
    #[pyclass(frozen)]
    struct RelaxedLandings {
        reading: ::relaxed_fill::Reading,
        drawn: ::relaxed_fill::Drawn,
        directed: bool,
    }

    #[pymethods]
    impl RelaxedLandings {
        #[new]
        fn new(
            reading: &Bound<'_, PyAny>,
            drawn: &Bound<'_, PyAny>,
            directed: &Bound<'_, PyAny>,
        ) -> PyResult<Self> {
            let reading = relaxed_fill_reading::reading(reading)?;
            let drawn = relaxed_fill_reading::drawn(drawn)?;
            if !directed.is_exact_instance_of::<PyBool>() {
                return Err(PyTypeError::new_err(format!(
                    "directed must be a bool, not {}",
                    type_name(directed)?
                )));
            }
            Ok(RelaxedLandings {
                reading,
                drawn,
                directed: directed.is_truthy()?,
            })
        }
    }

    /// `landings`' landings at `cut` among `shapes`, each its layer, its
    /// line, its pad and the path of the drawing that draws it, "" where the
    /// cell draws it alone (`relaxed_fill::landings`).
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn relaxed_landings(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        landings: PyRef<'_, RelaxedLandings>,
        cut: &Bound<'_, PyAny>,
        shapes: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(String, Py<PyRect>, Py<PyRect>, String)>> {
        let tech = tech.get();
        let (cut, shapes) =
            relaxed_fill_reading::landing_shapes(py, tech, landings.reading, cut, shapes)?;
        let shapes = relaxed_fill_reading::metals(&shapes);
        let found = ::relaxed_fill::landings(
            &tech.tech,
            landings.reading,
            &landings.drawn,
            landings.directed,
            cut.metal(),
            &shapes,
        )
        .map_err(|failure| relaxed_failed(py, tech, failure))?;
        found
            .into_iter()
            .map(|(layer, line, pad, scope)| {
                Ok((
                    layer,
                    Py::new(py, PyRect::value(py, line)?)?,
                    Py::new(py, PyRect::value(py, pad)?)?,
                    scope,
                ))
            })
            .collect()
    }

    /// Whether `a` and `b`, `Shape`s of one net, leave a notch between them
    /// not wholly covered by `metal`, a list or a tuple of `Rect`s
    /// (`relaxed_fill::notched`).
    #[pyfunction]
    fn relaxed_notched(
        py: Python<'_>,
        room: &Bound<'_, RelaxedRoom>,
        a: &Bound<'_, PyAny>,
        b: &Bound<'_, PyAny>,
        metal: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        let a = relaxed_room_reading::shape(a, "a")?;
        let b = relaxed_room_reading::shape(b, "b")?;
        let metal = relaxed_room_reading::rects(metal, "metal")?;
        let room = room.get();
        let tech = &room.tech.get().tech;
        room.check(
            py,
            ::relaxed_fill::notched(tech, &room.room, a.metal(), b.metal(), &metal),
        )
    }

    /// Whether `shape`, a `Shape` of poly, stands nearer diffusion or a tap
    /// than the layout draws poly from them (`relaxed_fill::poly_blocked`).
    #[pyfunction]
    fn relaxed_poly_blocked(
        py: Python<'_>,
        room: &Bound<'_, RelaxedRoom>,
        shape: &Bound<'_, PyAny>,
        near: PyRef<'_, RelaxedNear>,
    ) -> PyResult<bool> {
        let shape = relaxed_room_reading::shape(shape, "shape")?;
        let room = room.get();
        let tech = &room.tech.get().tech;
        room.check(
            py,
            ::relaxed_fill::poly_blocked(tech, &room.room, shape.metal(), &near.near),
        )
    }

    /// The same-net fill that closes the notches that `new`, a list or a
    /// tuple of `Shape`s, would leave among `near`, by the pieces of `joined`
    /// (`relaxed_fill::notch_fill`): each fill its layer, its rectangle and
    /// its net, a relaxed strip, and why none closes them, a clause.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn relaxed_notch_fill(
        py: Python<'_>,
        room: &Bound<'_, RelaxedRoom>,
        new: &Bound<'_, PyAny>,
        near: PyRef<'_, RelaxedNear>,
        mut joined: PyRefMut<'_, Joined>,
    ) -> PyResult<(Vec<(String, Py<PyRect>, String)>, String)> {
        let new = relaxed_room_reading::shapes(new, "new")?;
        let room = room.get();
        let tech = &room.tech.get().tech;
        let (fills, why) = room.check(
            py,
            ::relaxed_fill::notch_fill(tech, &room.room, &new, &near.near, &mut joined.joined),
        )?;
        let fills = fills
            .into_iter()
            .map(|f| Ok((f.layer, Py::new(py, PyRect::value(py, f.rect)?)?, f.net)))
            .collect::<PyResult<_>>()?;
        Ok((fills, why))
    }

    /// The readers of the fill's bindings, each of a value that the module
    /// states exactly, a TypeError that names its type otherwise.
    mod relaxed_fill_reading {
        use super::*;

        /// The landings found, each its layer and two `Rect`s.
        #[allow(clippy::type_complexity)]
        pub(super) fn landed(
            py: Python<'_>,
            found: Vec<(String, Rect, Rect)>,
        ) -> PyResult<Vec<(String, Py<PyRect>, Py<PyRect>)>> {
            found
                .into_iter()
                .map(|(layer, line, pad)| {
                    Ok((
                        layer,
                        Py::new(py, PyRect::value(py, line)?)?,
                        Py::new(py, PyRect::value(py, pad)?)?,
                    ))
                })
                .collect()
        }

        /// `cut`, exactly a `Shape`, and those of `shapes`, exactly a list
        /// or a tuple of `Shape`s or a cell's own list of them, of its net
        /// on the conductors where `reading` reads its landings, each read:
        /// the only shapes that the landings read. A cell's finishing reads
        /// its landings at each of its cuts among the cut's net, which can
        /// hold a capacitor's thousands of cuts, so the shapes are walked
        /// once, each read by its layer, and on those conductors by its net,
        /// as the Python compared them: a name that isn't valid Unicode text
        /// is a UnicodeEncodeError, as anywhere at the boundary. A reading
        /// that reads no conductor at the cut, as the end pads at a
        /// capacitor's cut, reads, and so refuses, none of them, as the
        /// Python returned at once.
        pub(super) fn landing_shapes(
            py: Python<'_>,
            tech: &Tech,
            reading: ::relaxed_fill::Reading,
            cut: &Bound<'_, PyAny>,
            shapes: &Bound<'_, PyAny>,
        ) -> PyResult<(::relaxed_room::Kept, Vec<Read>)> {
            let read = relaxed_room_reading::shape(cut, "cut")?;
            let layers = ::relaxed_fill::landing_layers(&tech.tech, reading, &read.layer)
                .map_err(|failure| relaxed_failed(py, tech, failure))?;
            let is_list = shapes.is_exact_instance_of::<PyList>();
            let is_tuple = shapes.is_exact_instance_of::<PyTuple>();
            if !is_list && !is_tuple && !cells::is_shapes(shapes) {
                return Err(PyTypeError::new_err(format!(
                    "shapes must be a list or a tuple, not {}",
                    type_name(shapes)?
                )));
            }
            let mut found = Vec::new();
            if layers.is_empty() {
                return Ok((read, found));
            }
            let net = cut.cast::<PyShape>()?.get().net.as_ptr();
            // Whether a shape is on a landing conductor and of the cut's
            // net: Python's `==` of the exact strs that a `Shape` holds, as
            // text, which the cut's, as `read` holds it, is. Its layer is
            // read first, its net only on a landing conductor.
            let landing = |shape: &PyShape| -> PyResult<bool> {
                if !layers.contains(&shape.layer.bind(py).to_str()?) {
                    return Ok(false);
                }
                let shape_net = shape.net.bind(py);
                Ok(shape_net.as_ptr() == net || shape_net.to_str()? == &*read.net)
            };
            let mut look = |item: Bound<'_, PyAny>| -> PyResult<()> {
                read_items(1);
                let Ok(shape) = item.cast::<PyShape>() else {
                    return Err(PyTypeError::new_err(format!(
                        "shapes must be Shapes, not {}",
                        type_name(&item)?
                    )));
                };
                if landing(shape.get())? {
                    found.push(exact_shape(&item, "shapes")?);
                }
                Ok(())
            };
            if is_list {
                shapes.cast::<PyList>()?.iter().try_for_each(&mut look)?;
            } else if is_tuple {
                shapes.cast::<PyTuple>()?.iter().try_for_each(&mut look)?;
            } else if let Some(kept) = cells::shapes_kept(shapes, &landing) {
                // A cell's own list, walked in place, its landings' shapes
                // read once it is let go of.
                for shape in kept? {
                    found.push(exact_shape(shape.bind(py).as_any(), "shapes")?);
                }
            }
            Ok((read, found))
        }

        /// The shapes read, as the room's crates borrow them.
        pub(super) fn metals(shapes: &[Read]) -> Vec<::relaxed_room::Metal<'_>> {
            shapes
                .iter()
                .map(|s| ::relaxed_room::Metal {
                    layer: &s.layer,
                    rect: s.rect,
                    net: &s.net,
                })
                .collect()
        }

        /// `value`, the str "end_pads" or "enclosures".
        pub(super) fn reading(value: &Bound<'_, PyAny>) -> PyResult<::relaxed_fill::Reading> {
            match exact_text(value, "reading")?.as_str() {
                "end_pads" => Ok(::relaxed_fill::Reading::EndPads),
                "enclosures" => Ok(::relaxed_fill::Reading::Enclosures),
                _ => Err(PyValueError::new_err(
                    "reading must be \"end_pads\" or \"enclosures\"",
                )),
            }
        }

        /// `value`, a dict of tuples of a layer and a net to lists of tuples
        /// of a path and a `Rect`, each read, but the pieces of an empty
        /// path, the cell's own, kept out: the landings read only another
        /// drawing's, so that a cell's own metal, which `Layout.finish`
        /// gives, isn't searched at each landing; the others are filed by
        /// their spans, which each landing reads about it (!1211's review).
        pub(super) fn drawn(value: &Bound<'_, PyAny>) -> PyResult<::relaxed_fill::Drawn> {
            const KEYS: &str = "drawn's keys must be tuples of a layer and a net";
            const PIECES: &str = "drawn's pieces must be tuples of a path and a Rect";
            if !value.is_exact_instance_of::<PyDict>() {
                return Err(PyTypeError::new_err(format!(
                    "drawn must be a dict of tuples of strs to lists, not {}",
                    type_name(value)?
                )));
            }
            let mut found = ::relaxed_fill::Drawn::new();
            for (key, pieces) in value.cast::<PyDict>()?.iter() {
                let fields = exact_tuple(&key, 2, KEYS)?;
                let key = (
                    exact_text(&fields[0], "drawn's layer")?,
                    exact_text(&fields[1], "drawn's net")?,
                );
                for piece in listed(&pieces, "drawn's pieces")? {
                    let fields = exact_tuple(&piece, 2, PIECES)?;
                    let path = exact_text(&fields[0], "a piece's path")?;
                    let rect = exact_rect(&fields[1], "a piece's rectangle")?;
                    if !path.is_empty() {
                        found.push(&key.0, &key.1, path, rect);
                    }
                }
            }
            Ok(found)
        }
    }

    // relaxed_rules.py's end pads' rounds, their finishing on the finished
    // geometry and the relaxed enclosures' check (`relaxed_pads`), on the
    // room's and the fill's bindings: each taking exactly the types that the
    // module states, refused otherwise with a TypeError that names its type,
    // calling nothing of it. A cut comes back by its place among those given,
    // which the module maps to its own. The landings are a `Landings`' data,
    // or a caller's own callable's, called back. Their readers are in
    // `relaxed_pads_reading`.

    /// The reading of the landings at a cut that the rounds call: a
    /// `Landings`', read as data (`relaxed_pads::Landings`), or a caller's
    /// own callable, called with the Python `Tech`, the cut as given and
    /// its net's shapes, made `Shape`s, which gives a list or a tuple of
    /// tuples of a line and a pad.
    enum PadReading<'a, 'py> {
        Landings(&'a RelaxedLandings),
        Called {
            call: Bound<'py, PyAny>,
            tech: Bound<'py, PyAny>,
            cuts: &'a [Bound<'py, PyAny>],
        },
    }

    impl ::relaxed_pads::Candidates<PyErr> for PadReading<'_, '_> {
        fn read(
            &mut self,
            tech: &::tech::Tech,
            cut: usize,
            at: &::relaxed_pads::Scoped,
            shapes: &::relaxed_pads::NetShapes,
        ) -> Result<
            Vec<(::relaxed_pads::Scoped, ::relaxed_pads::Scoped)>,
            ::relaxed_pads::Stop<PyErr>,
        > {
            use ::relaxed_pads::Stop;
            match self {
                PadReading::Landings(landings) => ::relaxed_pads::Landings {
                    reading: landings.reading,
                    drawn: &landings.drawn,
                    directed: landings.directed,
                }
                .read(tech, cut, at, shapes),
                PadReading::Called { call, tech, cuts } => {
                    let py = call.py();
                    let given = shapes
                        .all()
                        .iter()
                        .map(|shape| relaxed_pads_reading::made(py, shape))
                        .collect::<PyResult<Vec<_>>>()
                        .map_err(Stop::Caller)?;
                    let given = PyList::new(py, given).map_err(Stop::Caller)?;
                    let found = call
                        .call1((tech.clone(), cuts[cut].clone(), given))
                        .map_err(Stop::Caller)?;
                    relaxed_pads_reading::landings(&found).map_err(Stop::Caller)
                }
            }
        }
    }

    /// Why the rounds stopped, as Python raised it.
    fn pads_failed(py: Python<'_>, tech: &Tech, stop: ::relaxed_pads::Stop<PyErr>) -> PyErr {
        use ::connectivity::Refusal;
        use ::relaxed_pads::Stop;
        match stop {
            Stop::Room(failure) => relaxed_failed(py, tech, failure),
            Stop::Notches(refusal) => match refusal {
                Refusal::Rules(error) => tech.fail(py, error),
                Refusal::Grown => past_64_bits(),
                Refusal::Emptied(empty) => emptied(empty),
                Refusal::Edge(value) => edge_past_64_bits(value),
                Refusal::KLayout(words) => PyTypeError::new_err(words),
                Refusal::Asked(never) => match never {},
            },
            Stop::Caller(error) => error,
        }
    }

    /// The reading that `candidates` gives: a `_core.RelaxedLandings`'
    /// data, or else a callable, called back with `given`, the Python
    /// `Tech`, and each cut of `cuts` as given.
    fn pad_reading<'a, 'py>(
        candidates: &'a Bound<'py, PyAny>,
        given: &Bound<'py, PyAny>,
        cuts: &'a [Bound<'py, PyAny>],
    ) -> PyResult<PadReading<'a, 'py>> {
        if let Ok(landings) = candidates.cast::<RelaxedLandings>() {
            return Ok(PadReading::Landings(landings.get()));
        }
        if !candidates.is_callable() {
            return Err(PyTypeError::new_err(format!(
                "candidates must be a Landings or callable, not {}",
                type_name(candidates)?
            )));
        }
        Ok(PadReading::Called {
            call: candidates.clone(),
            tech: given.clone(),
            cuts,
        })
    }

    /// The end pads that `cuts`, `Shape`s, take among `obstacles`, `Shape`s
    /// in `_in_order`'s order, at the landings that `candidates` reads,
    /// with their fills, and why those not drawn aren't
    /// (`relaxed_pads::end_pads`): each outcome's cut, by its place, its
    /// line, its pad or None, why, and its fills, `Shape`s. `given` is the
    /// Python `Tech` that a caller's own reading takes, `tech` its rules.
    #[pyfunction]
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn relaxed_end_pads(
        py: Python<'_>,
        given: &Bound<'_, PyAny>,
        tech: &Bound<'_, Tech>,
        room: &Bound<'_, RelaxedRoom>,
        cuts: &Bound<'_, PyAny>,
        obstacles: &Bound<'_, PyAny>,
        net_images: &Bound<'_, PyAny>,
        matched_groups: &Bound<'_, PyAny>,
        no_end_pads: &Bound<'_, PyAny>,
        no_notch_fill: &Bound<'_, PyAny>,
        candidates: &Bound<'_, PyAny>,
        stated_why: &Bound<'_, PyAny>,
        keep_pins: &Bound<'_, PyAny>,
        match_pads: &Bound<'_, PyAny>,
        cut_vias: &Bound<'_, PyAny>,
    ) -> PyResult<
        Vec<(
            usize,
            Py<PyShape>,
            Option<Py<PyShape>>,
            String,
            Vec<Py<PyShape>>,
        )>,
    > {
        use relaxed_pads_reading as read;
        let values = listed(cuts, "cuts")?;
        let cuts = values
            .iter()
            .map(|cut| read::scoped(cut, "cuts"))
            .collect::<PyResult<Vec<_>>>()?;
        let obstacles = read::scoped_all(obstacles, "obstacles")?;
        let images = relaxed_widths_reading::images(net_images)?;
        let matched_groups = read::matched_groups(matched_groups)?;
        let no_end_pads = read::statements(no_end_pads, "no_end_pads", read::PADS)?;
        let no_notch_fill = read::statements(no_notch_fill, "no_notch_fill", read::FILLS)?;
        let stated_why = exact_text(stated_why, "stated_why")?;
        let keep_pins = read::flag(keep_pins, "keep_pins")?;
        let match_pads = read::flag(match_pads, "match_pads")?;
        let cut_vias = read::cut_vias(cut_vias)?;
        let mut reading = pad_reading(candidates, given, &values)?;
        let options = ::relaxed_pads::Options {
            images: &images,
            matched_groups: &matched_groups,
            no_end_pads: &no_end_pads,
            no_notch_fill: &no_notch_fill,
            stated_why: &stated_why,
            keep_pins,
            match_pads,
            cut_vias: cut_vias.as_ref(),
        };
        let room = room.get();
        let tech = tech.get();
        let found = ::relaxed_pads::end_pads(
            &tech.tech,
            &room.tech.get().tech,
            &room.room,
            &cuts,
            &obstacles,
            &options,
            &mut reading,
        )
        .map_err(|stop| pads_failed(py, tech, stop))?;
        found
            .into_iter()
            .map(|outcome| {
                Ok((
                    outcome.cut,
                    read::made(py, &outcome.line)?,
                    outcome.pad.map(|pad| read::made(py, &pad)).transpose()?,
                    outcome.why,
                    outcome
                        .fills
                        .into_iter()
                        .map(|fill| read::made(py, &::relaxed_pads::Scoped::made(fill)))
                        .collect::<PyResult<_>>()?,
                ))
            })
            .collect()
    }

    /// G13's check of the finished cell's relaxed enclosures
    /// (`relaxed_pads::enclosure_findings`): each finding's line, a `Shape`,
    /// the relaxed figure, the enclosure drawn, what explains it and why,
    /// of `cuts`, `Shape`s, among `finished`, `Shape`s in `_in_order`'s
    /// order, with `outcomes`, `EndPad`s, and `statements`,
    /// `LeastEnclosures`.
    #[pyfunction]
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn relaxed_enclosure_findings(
        py: Python<'_>,
        given: &Bound<'_, PyAny>,
        tech: &Bound<'_, Tech>,
        room: &Bound<'_, RelaxedRoom>,
        cuts: &Bound<'_, PyAny>,
        finished: &Bound<'_, PyAny>,
        outcomes: &Bound<'_, PyAny>,
        statements: &Bound<'_, PyAny>,
        candidates: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(Py<PyShape>, i64, Py<PyInt>, &'static str, String)>> {
        use relaxed_pads_reading as read;
        let values = listed(cuts, "cuts")?;
        let cuts = values
            .iter()
            .map(|cut| read::scoped(cut, "cuts"))
            .collect::<PyResult<Vec<_>>>()?;
        let finished = read::scoped_all(finished, "finished")?;
        let outcomes = read::outcomes(outcomes)?;
        let statements = read::statements(statements, "statements", read::ENCLOSURES)?;
        let mut reading = pad_reading(candidates, given, &values)?;
        let room = room.get();
        let tech = tech.get();
        let found = ::relaxed_pads::enclosure_findings(
            &tech.tech,
            &room.tech.get().tech,
            &room.room,
            &cuts,
            &finished,
            &outcomes,
            &statements,
            &mut reading,
        )
        .map_err(|unread| match unread {
            ::relaxed_pads::Unread::Stop(stop) => pads_failed(py, tech, stop),
            // Python's `assert relaxed is not None`.
            ::relaxed_pads::Unread::NoFigure => PyAssertionError::new_err(()),
        })?;
        found
            .into_iter()
            .map(|finding| {
                Ok((
                    read::made(py, &::relaxed_pads::Scoped::made(finding.line))?,
                    finding.target,
                    wide_int(py, finding.drawn).unbind(),
                    finding.statement,
                    finding.why,
                ))
            })
            .collect()
    }

    /// Whether `statement`, a `NoEndPads`, a `NoNotchFill` or a
    /// `LeastEnclosures`, covers the end of `line`, a `Shape`, at `cut`, a
    /// `Shape` or None, by `cut_vias`, a dict of tuples of a layer and a
    /// `Rect` to strs or None (`relaxed_pads::covers`).
    #[pyfunction]
    fn relaxed_covers(
        statement: &Bound<'_, PyAny>,
        line: &Bound<'_, PyAny>,
        cut: &Bound<'_, PyAny>,
        cut_vias: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        use relaxed_pads_reading as read;
        let statement = read::statement(statement, "statement", read::COVERING)?;
        let line = read::scoped(line, "line")?;
        let cut = if cut.is_none() {
            None
        } else {
            Some(read::scoped(cut, "cut")?)
        };
        let cut_vias = read::cut_vias(cut_vias)?;
        Ok(::relaxed_pads::covers(
            &statement,
            &line,
            cut.as_ref(),
            cut_vias.as_ref(),
        ))
    }

    /// The readers of the rounds' bindings, each of a value that the module
    /// states exactly, a TypeError that names its type otherwise.
    mod relaxed_pads_reading {
        use std::collections::{HashMap, HashSet};

        use pyo3::types::{PyFrozenSet, PySet};

        use super::*;

        static NO_END_PADS: PyOnceLock<Py<PyType>> = PyOnceLock::new();
        static NO_NOTCH_FILL: PyOnceLock<Py<PyType>> = PyOnceLock::new();
        static LEAST_ENCLOSURES: PyOnceLock<Py<PyType>> = PyOnceLock::new();
        static END_PAD: PyOnceLock<Py<PyType>> = PyOnceLock::new();

        /// A kind of statement that a reader takes: its class's lock, its
        /// name in statements.py, and its kind.
        pub(super) type Kind = (
            &'static PyOnceLock<Py<PyType>>,
            &'static str,
            ::statements::Relaxed,
        );

        const NO_END_PADS_KIND: Kind =
            (&NO_END_PADS, "NoEndPads", ::statements::Relaxed::NoEndPads);
        const NO_NOTCH_FILL_KIND: Kind = (
            &NO_NOTCH_FILL,
            "NoNotchFill",
            ::statements::Relaxed::NoNotchFill,
        );
        const LEAST_ENCLOSURES_KIND: Kind = (
            &LEAST_ENCLOSURES,
            "LeastEnclosures",
            ::statements::Relaxed::LeastEnclosures,
        );

        /// `end_pads`' `no_end_pads`, `no_notch_fill`, `enclosure_findings`'
        /// statements, and what `covers` takes.
        pub(super) const PADS: &[Kind] = &[NO_END_PADS_KIND, LEAST_ENCLOSURES_KIND];
        pub(super) const FILLS: &[Kind] = &[NO_NOTCH_FILL_KIND];
        pub(super) const ENCLOSURES: &[Kind] = &[LEAST_ENCLOSURES_KIND];
        pub(super) const COVERING: &[Kind] =
            &[NO_END_PADS_KIND, NO_NOTCH_FILL_KIND, LEAST_ENCLOSURES_KIND];

        /// `value`, exactly a `Shape`, with its scope and its source.
        pub(super) fn scoped(
            value: &Bound<'_, PyAny>,
            what: &str,
        ) -> PyResult<::relaxed_pads::Scoped> {
            let shape = relaxed_room_reading::shape(value, what)?;
            let held = value.cast::<PyShape>()?.get();
            Ok(::relaxed_pads::Scoped {
                shape,
                scope: held.scope.bind(value.py()).to_str()?.to_owned(),
                source: held.source,
            })
        }

        /// `value`, a list or a tuple of `Shape`s, each with its scope and
        /// its source.
        pub(super) fn scoped_all(
            value: &Bound<'_, PyAny>,
            what: &str,
        ) -> PyResult<Vec<::relaxed_pads::Scoped>> {
            listed(value, what)?
                .iter()
                .map(|item| scoped(item, what))
                .collect()
        }

        /// A `Shape` of `shape`'s fields, its drawing and its source.
        pub(super) fn made(
            py: Python<'_>,
            shape: &::relaxed_pads::Scoped,
        ) -> PyResult<Py<PyShape>> {
            let kept = &shape.shape;
            Py::new(
                py,
                PyShape {
                    layer: PyString::new(py, &kept.layer).unbind(),
                    rect: Py::new(py, PyRect::value(py, kept.rect)?)?,
                    net: PyString::new(py, &kept.net).unbind(),
                    source: shape.source,
                    relaxed_strip: kept.relaxed_strip,
                    scope: PyString::new(py, &shape.scope).unbind(),
                },
            )
        }

        /// What a caller's own reading gave: a list or a tuple of tuples of a
        /// line and a pad, each exactly a `Shape`, with its scope and source.
        pub(super) fn landings(
            value: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<(::relaxed_pads::Scoped, ::relaxed_pads::Scoped)>> {
            const WHAT: &str = "a landing must be a tuple of a line and a pad";
            listed(value, "candidates' landings")?
                .iter()
                .map(|landing| {
                    let fields = exact_tuple(landing, 2, WHAT)?;
                    Ok((
                        scoped(&fields[0], "a landing's line")?,
                        scoped(&fields[1], "a landing's pad")?,
                    ))
                })
                .collect()
        }

        /// `value`, a list or a tuple of matched groups, each a list or a
        /// tuple of its members' nets, each a frozenset, a set, a list or a
        /// tuple of strs.
        pub(super) fn matched_groups(
            value: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<Vec<HashSet<String>>>> {
            listed(value, "matched_groups")?
                .iter()
                .map(|group| {
                    listed(group, "a matched group")?
                        .iter()
                        .map(|nets| {
                            let collection = nets.is_exact_instance_of::<PyFrozenSet>()
                                || nets.is_exact_instance_of::<PySet>()
                                || nets.is_exact_instance_of::<PyList>()
                                || nets.is_exact_instance_of::<PyTuple>();
                            if !collection {
                                return Err(PyTypeError::new_err(format!(
                                    "a matched member's nets must be a frozenset, a set, a list \
                                     or a tuple of strs, not {}",
                                    type_name(nets)?
                                )));
                            }
                            nets.try_iter()?
                                .map(|net| exact_text(&net?, "a matched net"))
                                .collect()
                        })
                        .collect()
                })
                .collect()
        }

        /// `value`, exactly one of `kinds`' classes, as the crate reads it.
        pub(super) fn statement(
            value: &Bound<'_, PyAny>,
            what: &str,
            kinds: &[Kind],
        ) -> PyResult<::statements::Relaxation> {
            let py = value.py();
            for (lock, name, kind) in kinds {
                let class = lock.import(py, "ledare.layout.statements", name)?;
                if !value.get_type().is(class) {
                    continue;
                }
                let field = |name: &str| -> PyResult<Bound<'_, PyAny>> {
                    value.getattr(PyString::intern(py, name))
                };
                return Ok(::statements::Relaxation {
                    kind: *kind,
                    nets: relaxed_room_reading::strs(&field("nets")?, "a statement's nets")?,
                    layers: relaxed_room_reading::strs(&field("layers")?, "a statement's layers")?,
                    why: exact_text(&field("why")?, "a statement's why")?,
                    at: if *kind == ::statements::Relaxed::NoEndPads {
                        relaxed_room_reading::strs(&field("at")?, "a statement's vias")?
                    } else {
                        Vec::new()
                    },
                });
            }
            let names: Vec<&str> = kinds.iter().map(|(_, name, _)| *name).collect();
            Err(PyTypeError::new_err(format!(
                "{what} must be {}, not {}",
                names.join(" or "),
                type_name(value)?
            )))
        }

        /// `value`, a list or a tuple of `kinds`' statements.
        pub(super) fn statements(
            value: &Bound<'_, PyAny>,
            what: &str,
            kinds: &[Kind],
        ) -> PyResult<Vec<::statements::Relaxation>> {
            listed(value, what)?
                .iter()
                .map(|item| statement(item, what, kinds))
                .collect()
        }

        /// `value`, exactly a bool.
        pub(super) fn flag(value: &Bound<'_, PyAny>, what: &str) -> PyResult<bool> {
            if !value.is_exact_instance_of::<PyBool>() {
                return Err(PyTypeError::new_err(format!(
                    "{what} must be a bool, not {}",
                    type_name(value)?
                )));
            }
            value.is_truthy()
        }

        /// `value`, None or a dict of tuples of a layer and a `Rect` to strs,
        /// each routing via's cuts by their layer and rectangle.
        pub(super) fn cut_vias(
            value: &Bound<'_, PyAny>,
        ) -> PyResult<Option<HashMap<(String, Rect), String>>> {
            const KEYS: &str = "cut_vias' keys must be tuples of a layer and a Rect";
            if value.is_none() {
                return Ok(None);
            }
            if !value.is_exact_instance_of::<PyDict>() {
                return Err(PyTypeError::new_err(format!(
                    "cut_vias must be a dict of tuples of a layer and a Rect to strs, not {}",
                    type_name(value)?
                )));
            }
            let mut found = HashMap::new();
            for (key, via) in value.cast::<PyDict>()?.iter() {
                let fields = exact_tuple(&key, 2, KEYS)?;
                found.insert(
                    (
                        exact_text(&fields[0], "a cut's layer")?,
                        exact_rect(&fields[1], "a cut's rectangle")?,
                    ),
                    exact_text(&via, "a cut's via")?,
                );
            }
            Ok(Some(found))
        }

        /// `value`, a list or a tuple of `EndPad`s: each outcome's cut, its
        /// line's layer and why.
        pub(super) fn outcomes(
            value: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<(::relaxed_room::Kept, String, String)>> {
            let py = value.py();
            listed(value, "outcomes")?
                .iter()
                .map(|outcome| {
                    relaxed_room_reading::instance(
                        outcome,
                        &END_PAD,
                        "ledare.layout.relaxed_rules",
                        "EndPad",
                        "outcomes",
                    )?;
                    let cut = relaxed_room_reading::shape(
                        &outcome.getattr(intern!(py, "cut"))?,
                        "an EndPad's cut",
                    )?;
                    let line = relaxed_room_reading::shape(
                        &outcome.getattr(intern!(py, "line"))?,
                        "an EndPad's line",
                    )?;
                    let why = exact_text(&outcome.getattr(intern!(py, "why"))?, "an EndPad's why")?;
                    Ok((cut, line.layer, why))
                })
                .collect()
        }
    }

    // relaxed_rules.py's end caps and the finished cell's spaces
    // (`relaxed_caps`), on the room's, the fill's and the rounds' bindings:
    // each taking exactly the types that the module states, refused
    // otherwise with a TypeError that names its type, calling nothing of it.
    // A gate comes back by its place among those given, and a placed shape
    // by its place among those placed, which the module maps to its own.
    // Their readers are in `relaxed_caps_reading`.

    /// The free ends of `gates`, `Shape`s, among `shapes`, `Shape`s, at the
    /// least end cap, each the gate by its place, the end and the strip that
    /// lengthens it (`relaxed_caps::end_cap_candidates`).
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn relaxed_end_cap_candidates(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        gates: &Bound<'_, PyAny>,
        shapes: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(usize, &'static str, Py<PyShape>)>> {
        let gates = relaxed_room_reading::shapes(gates, "gates")?;
        let shapes = relaxed_room_reading::shapes(shapes, "shapes")?;
        let tech = tech.get();
        let found = ::relaxed_caps::end_cap_candidates(&tech.tech, &gates, &shapes)
            .map_err(|failure| relaxed_failed(py, tech, failure))?;
        found
            .into_iter()
            .map(|(gate, end, strip)| {
                Ok((
                    gate,
                    end,
                    relaxed_pads_reading::made(py, &::relaxed_pads::Scoped::made(strip))?,
                ))
            })
            .collect()
    }

    /// The end caps that `gates`, `Shape`s, take among `obstacles`,
    /// `Shape`s in `_in_order`'s order, each the gate by its place, the end,
    /// its strip or None, and why (`relaxed_caps::end_caps`): `net_images`
    /// a dict of str to str, `matched` a list or a tuple of a frozenset, a
    /// set, a list or a tuple of `Rect`s, `least_end_caps` `LeastEndCaps`.
    #[pyfunction]
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn relaxed_end_caps(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        room: &Bound<'_, RelaxedRoom>,
        gates: &Bound<'_, PyAny>,
        obstacles: &Bound<'_, PyAny>,
        net_images: &Bound<'_, PyAny>,
        matched: &Bound<'_, PyAny>,
        least_end_caps: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(usize, &'static str, Option<Py<PyShape>>, String)>> {
        use relaxed_caps_reading as read;
        let gates = relaxed_room_reading::shapes(gates, "gates")?;
        let obstacles = relaxed_room_reading::shapes(obstacles, "obstacles")?;
        let images = relaxed_widths_reading::images(net_images)?;
        let matched = read::matched(matched)?;
        let least_end_caps = read::statements(least_end_caps, "least_end_caps")?;
        let room = room.get();
        let tech = tech.get();
        let found = ::relaxed_caps::end_caps(
            &tech.tech,
            &room.tech.get().tech,
            &room.room,
            &gates,
            &obstacles,
            &images,
            &matched,
            &least_end_caps,
        )
        .map_err(|failure| relaxed_failed(py, tech, failure))?;
        found
            .into_iter()
            .map(|cap| {
                Ok((
                    cap.gate,
                    cap.end,
                    cap.strip
                        .map(|strip| {
                            relaxed_pads_reading::made(py, &::relaxed_pads::Scoped::made(strip))
                        })
                        .transpose()?,
                    cap.why,
                ))
            })
            .collect()
    }

    /// G13's check of the finished cell's end caps
    /// (`relaxed_caps::end_cap_findings`): each finding's gate, by its place
    /// among `gates`, `Shape`s, the relaxed and the least end cap, what
    /// explains it and why, among `finished`, `Shape`s in `_in_order`'s
    /// order, with `outcomes`, `EndCap`s, and `statements`, `LeastEndCaps`.
    #[pyfunction]
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn relaxed_end_cap_findings(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        room: &Bound<'_, RelaxedRoom>,
        gates: &Bound<'_, PyAny>,
        finished: &Bound<'_, PyAny>,
        outcomes: &Bound<'_, PyAny>,
        statements: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(usize, i64, Py<PyInt>, &'static str, String)>> {
        use relaxed_caps_reading as read;
        let gates = relaxed_room_reading::shapes(gates, "gates")?;
        let finished = relaxed_room_reading::shapes(finished, "finished")?;
        let outcomes = read::outcomes(outcomes)?;
        let statements = read::statements(statements, "statements")?;
        let room = room.get();
        let tech = tech.get();
        let found = ::relaxed_caps::end_cap_findings(
            &tech.tech,
            &room.tech.get().tech,
            &room.room,
            &gates,
            &finished,
            &outcomes,
            &statements,
        )
        .map_err(|failure| relaxed_failed(py, tech, failure))?;
        Ok(read::findings(py, found))
    }

    /// G13's check of the finished cell's spaces
    /// (`relaxed_caps::space_findings`): each finding's shape, by its place
    /// among `placed`, a list or a tuple of tuples of a path and a `Shape`,
    /// the relaxed space, the space that it stands at, and what explains it
    /// and why, on `tech`'s rules. A metal's relaxed space reads no least
    /// rows, so that none of a `Tech`'s `least_rows` is read.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn relaxed_space_findings(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        room: &Bound<'_, RelaxedRoom>,
        placed: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(usize, i64, Py<PyInt>, &'static str, String)>> {
        let placed = relaxed_caps_reading::placed(placed)?;
        let room = room.get();
        let core = tech.get();
        let found = ::relaxed_caps::space_findings(&core.tech, &room.room, &placed)
            .map_err(|failure| relaxed_failed(py, core, failure))?;
        Ok(relaxed_caps_reading::findings(py, found))
    }

    /// The readers of the end caps' bindings, each of a value that the
    /// module states exactly, a TypeError that names its type otherwise.
    mod relaxed_caps_reading {
        use pyo3::types::{PyFrozenSet, PySet};

        use super::*;

        static LEAST_END_CAPS: PyOnceLock<Py<PyType>> = PyOnceLock::new();
        static END_CAP: PyOnceLock<Py<PyType>> = PyOnceLock::new();

        /// `value`, a list or a tuple of `LeastEndCaps`.
        pub(super) fn statements(
            value: &Bound<'_, PyAny>,
            what: &str,
        ) -> PyResult<Vec<::statements::Relaxation>> {
            let kind: relaxed_pads_reading::Kind = (
                &LEAST_END_CAPS,
                "LeastEndCaps",
                ::statements::Relaxed::LeastEndCaps,
            );
            relaxed_pads_reading::statements(value, what, &[kind])
        }

        /// `value`, a list or a tuple of matched groups, each its members'
        /// channels, a frozenset, a set, a list or a tuple of `Rect`s.
        pub(super) fn matched(value: &Bound<'_, PyAny>) -> PyResult<Vec<Vec<Rect>>> {
            listed(value, "matched")?
                .iter()
                .map(|channels| {
                    let collection = channels.is_exact_instance_of::<PyFrozenSet>()
                        || channels.is_exact_instance_of::<PySet>()
                        || channels.is_exact_instance_of::<PyList>()
                        || channels.is_exact_instance_of::<PyTuple>();
                    if !collection {
                        return Err(PyTypeError::new_err(format!(
                            "a matched group's channels must be a frozenset, a set, a list \
                             or a tuple of Rects, not {}",
                            type_name(channels)?
                        )));
                    }
                    channels
                        .try_iter()?
                        .map(|channel| exact_rect(&channel?, "a matched channel"))
                        .collect()
                })
                .collect()
        }

        /// `value`, a list or a tuple of `EndCap`s: each its gate, its end
        /// and why.
        pub(super) fn outcomes(
            value: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<(::relaxed_room::Kept, String, String)>> {
            let py = value.py();
            listed(value, "outcomes")?
                .iter()
                .map(|outcome| {
                    relaxed_room_reading::instance(
                        outcome,
                        &END_CAP,
                        "ledare.layout.relaxed_rules",
                        "EndCap",
                        "outcomes",
                    )?;
                    let gate = relaxed_room_reading::shape(
                        &outcome.getattr(intern!(py, "gate"))?,
                        "an EndCap's gate",
                    )?;
                    let end = exact_text(&outcome.getattr(intern!(py, "end"))?, "an EndCap's end")?;
                    let why = exact_text(&outcome.getattr(intern!(py, "why"))?, "an EndCap's why")?;
                    Ok((gate, end, why))
                })
                .collect()
        }

        /// `value`, a list or a tuple of tuples of a path and a `Shape`,
        /// each with its source and the object that it is.
        pub(super) fn placed(value: &Bound<'_, PyAny>) -> PyResult<Vec<::relaxed_caps::Placed>> {
            const WHAT: &str = "placed must be tuples of a path and a Shape";
            listed(value, "placed")?
                .iter()
                .map(|item| {
                    let fields = exact_tuple(item, 2, WHAT)?;
                    let path = exact_text(&fields[0], "a placed shape's path")?;
                    let shape = relaxed_room_reading::shape(&fields[1], "placed")?;
                    let source = fields[1].cast::<PyShape>()?.get().source;
                    Ok(::relaxed_caps::Placed {
                        path,
                        shape,
                        source,
                        // The object, which Python's `id` named.
                        object: fields[1].as_ptr() as usize,
                    })
                })
                .collect()
        }

        /// The findings, each its shape's place, the two figures, what
        /// explains it and why.
        #[allow(clippy::type_complexity)]
        pub(super) fn findings(
            py: Python<'_>,
            found: Vec<::relaxed_caps::Finding>,
        ) -> Vec<(usize, i64, Py<PyInt>, &'static str, String)> {
            found
                .into_iter()
                .map(|f| {
                    (
                        f.shape,
                        f.target,
                        wide_int(py, f.drawn).unbind(),
                        f.statement,
                        f.why,
                    )
                })
                .collect()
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

    /// The narrow shapes of a piece of one net's wide metal that stand
    /// nearer another shape of their layer than the wide metal's space, on
    /// a layer whose decks hold the piece wide whole
    /// (`spacing::wide_stub_problems`). The rules' errors are the `Tech`'s.
    #[pyfunction]
    fn wide_stub_problems(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        shapes: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<String>> {
        let tech = tech.get();
        let read = read(shapes)?;
        let found = spacing::wide_stub_problems(&tech.tech, &self::shapes(&read));
        tech.check(py, found)
    }

    /// The MIM capacitors' bottom plates of `shapes` as their decks grow
    /// them (`spacing::deck_plates`), each its layer, its capacitor's space
    /// and its parts, each part and the reach that it lies within as four
    /// ints.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn deck_plates(
        tech: &Bound<'_, Tech>,
        shapes: &Bound<'_, PyAny>,
    ) -> PyResult<
        Vec<(
            String,
            i64,
            Vec<((i64, i64, i64, i64), (i64, i64, i64, i64))>,
        )>,
    > {
        let read = read(shapes)?;
        let out = |r: &Rect| (r.x0, r.y0, r.x1, r.y1);
        Ok(spacing::deck_plates(&tech.get().tech, &self::shapes(&read))
            .iter()
            .map(|plate| {
                let parts = plate
                    .parts
                    .iter()
                    .map(|(_, part, reach)| (out(part), out(reach)))
                    .collect();
                (plate.layer.to_string(), plate.space, parts)
            })
            .collect())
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

    // rows:placed, of the crate `placed` and of model/'s `row_gaps`
    // (`adjacent`), which rows/placed.py, rows/facing.py and
    // native_ports.py call.

    /// The rows of each gap between rows, by their index, whose frames are
    /// `frames` (`row_gaps::adjacent`).
    #[pyfunction]
    fn adjacent(frames: Vec<PyBackedStr>) -> Vec<(usize, usize)> {
        row_gaps::adjacent(&frames)
    }

    /// Where frames are aligned, as placed.py's `Align` gives it: "top",
    /// "bottom" or a tuple of rows' names, None where one frame is placed.
    /// Any other value names no row, as Python's comparisons find.
    fn align_of(align: Option<&Bound<'_, PyAny>>) -> PyResult<Option<placed::Align>> {
        let Some(align) = align else {
            return Ok(None);
        };
        if let Ok(side) = align.extract::<PyBackedStr>() {
            return Ok(Some(match &*side {
                "top" => placed::Align::Top,
                "bottom" => placed::Align::Bottom,
                _ => placed::Align::Named(Vec::new()),
            }));
        }
        if align.is_instance_of::<PyTuple>() {
            return Ok(Some(placed::Align::Named(align.extract()?)));
        }
        Ok(Some(placed::Align::Named(Vec::new())))
    }

    /// Each frame's row that the alignment holds, by its index among the
    /// rows (`placed::aligned`), or Python's error where its rows don't
    /// hold what it reads.
    #[pyfunction]
    #[pyo3(signature = (frames, row_frames, row_names, align))]
    fn aligned(
        frames: Vec<PyBackedStr>,
        row_frames: Vec<PyBackedStr>,
        row_names: Vec<PyBackedStr>,
        align: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Vec<usize>> {
        let align = align_of(align)?;
        placed::aligned(&frames, &row_frames, &row_names, align.as_ref()).map_err(|failure| {
            match failure {
                placed::Unaligned::NoRows(frame) => PyKeyError::new_err(frame),
                placed::Unaligned::Index => PyIndexError::new_err(failure.to_string()),
                placed::Unaligned::Unnamed => PyRuntimeError::new_err(failure.to_string()),
            }
        })
    }

    /// A shape's edges as facing.py's rows give them: the bottom's and the
    /// top's row and height.
    type EdgesOut = ((String, i64), (String, i64));

    /// A frame's rows as facing.py reads them: each row's name, offset,
    /// envelope and clearance, every shape, and of each shape the row that
    /// owns it, None for none, and its edges, None for none.
    struct Frame {
        rows: Vec<(PyBackedStr, i64, Rect, i64)>,
        shapes: Vec<Read>,
        owners: Vec<Option<PyBackedStr>>,
        edges: Vec<Option<EdgesOut>>,
        /// The shapes as Python gave them, for an error's words.
        given: Py<PyAny>,
    }

    /// A frame as facing.py gives it: its rows, its shapes, and by shape
    /// its owner and its edges.
    type FrameIn<'py> = (
        Bound<'py, PyAny>,
        Bound<'py, PyAny>,
        Vec<Option<PyBackedStr>>,
        Vec<Option<EdgesOut>>,
    );

    fn frame_of(frame: &Bound<'_, PyAny>) -> PyResult<Frame> {
        let (rows, shapes, owners, edges): FrameIn<'_> = frame.extract()?;
        let rows = rows
            .try_iter()?
            .map(|row| {
                let (name, offset, envelope, clearance): (PyBackedStr, i64, Bound<'_, PyAny>, i64) =
                    row?.extract()?;
                Ok((name, offset, rect(&envelope)?, clearance))
            })
            .collect::<PyResult<Vec<_>>>()?;
        Ok(Frame {
            rows,
            shapes: read(&shapes)?,
            owners,
            edges,
            given: shapes.unbind(),
        })
    }

    fn placed_frame(frame: &Frame) -> placed::facing::Frame<'_> {
        placed::facing::Frame {
            rows: frame
                .rows
                .iter()
                .map(|(name, offset, envelope, clearance)| placed::facing::Row {
                    name,
                    offset: *offset,
                    envelope: *envelope,
                    clearance: *clearance,
                })
                .collect(),
            shapes: shapes(&frame.shapes),
            owners: frame.owners.iter().map(|o| o.as_deref()).collect(),
            edges: frame.edges.clone(),
        }
    }

    /// How far the frame `right` must move right to keep the rules from the
    /// frames `left` of it (`placed::facing::clearance`), each frame as
    /// `frame_of` reads it.
    #[pyfunction]
    fn frames_clearance(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        least_rows: &Bound<'_, PyAny>,
        left: &Bound<'_, PyAny>,
        right: &Bound<'_, PyAny>,
    ) -> PyResult<i64> {
        let tech = tech.get();
        let left = left
            .try_iter()?
            .map(|f| frame_of(&f?))
            .collect::<PyResult<Vec<_>>>()?;
        let right = frame_of(right)?;
        let views: Vec<_> = left.iter().map(placed_frame).collect();
        let found = placed::facing::clearance(
            &tech.tech,
            least(least_rows)?,
            &views,
            &placed_frame(&right),
        );
        found.map_err(|failure| facing_error(py, tech, &left, &right, failure))
    }

    /// Python's error of the facing's.
    fn facing_error(
        py: Python<'_>,
        tech: &Tech,
        left: &[Frame],
        right: &Frame,
        failure: placed::facing::Error,
    ) -> PyErr {
        match failure {
            placed::facing::Error::Tech(failure) => tech.fail(py, failure),
            placed::facing::Error::Unowned { frame, shape } => {
                let given = if frame < left.len() {
                    &left[frame].given
                } else {
                    &right.given
                };
                match given.bind(py).get_item(shape).and_then(|s| s.str()) {
                    Ok(words) => {
                        PyAssertionError::new_err(format!("no row owns {words} or sets its edges"))
                    }
                    Err(error) => error,
                }
            }
            placed::facing::Error::NoRow(_) => PyStopIteration::new_err(()),
            placed::facing::Error::Empty(empty) => PyValueError::new_err(empty.to_string()),
        }
    }

    /// The window of strap `strap`, contact `name`'s, on the native metal
    /// of `shapes` that covers it, and that metal's rectangle
    /// (`placed::window::vertical_window`); `error`, the caller's
    /// `CellError`, where none does.
    #[pyfunction]
    fn vertical_window(
        py: Python<'_>,
        tech: &Bound<'_, Tech>,
        name: &str,
        strap: &Bound<'_, PyAny>,
        shapes: &Bound<'_, PyAny>,
        error: &Bound<'_, PyType>,
    ) -> PyResult<(RectOut, RectOut)> {
        let tech = tech.get();
        let strap = read(PyTuple::new(py, [strap])?.as_any())?;
        let shapes = read(shapes)?;
        let found = placed::window::vertical_window(
            &tech.tech,
            name,
            &self::shapes(&strap)[0],
            &self::shapes(&shapes),
        );
        let (window, native) = found.map_err(|failure| match failure {
            placed::window::Error::Tech(failure) => tech.fail(py, failure),
            placed::window::Error::Uncovered(words) => PyErr::from_type(error.clone(), words),
            placed::window::Error::Empty(empty) => PyValueError::new_err(empty.to_string()),
        })?;
        let out = |r: Rect| (r.x0, r.y0, r.x1, r.y1);
        Ok((out(window), out(native)))
    }

    // The devices' drawing, of the crate `devices`, which primitives.py,
    // mos.py and passives.py call with the rules that their `Tech` holds.

    /// A rectangle as its four ints.
    type RectOut = (i64, i64, i64, i64);

    /// A shape as its layer, its rectangle's four ints and its net.
    type ShapeOut = (String, i64, i64, i64, i64, String);

    /// A shape of the caller's net as its layer and its rectangle's four
    /// ints.
    type NetlessOut = (String, i64, i64, i64, i64);

    /// A drawing as passives.py's `Drawing` holds it: its shapes, its
    /// terminals, each its device, name, shape and whether matched, whether
    /// it turns, and its clearance.
    type DrawingOut = (
        Vec<ShapeOut>,
        Vec<(String, String, ShapeOut, bool)>,
        bool,
        i64,
    );

    /// A `Dimensions` as its fields, its dicts as (layer, figure) pairs.
    type DimensionsOut = (
        i64,
        i64,
        i64,
        i64,
        Vec<String>,
        Vec<(String, i64)>,
        i64,
        i64,
        i64,
        Vec<(String, i64)>,
    );

    fn rect_out(rect: &Rect) -> RectOut {
        (rect.x0, rect.y0, rect.x1, rect.y1)
    }

    fn shape_out(shape: devices::Shape) -> ShapeOut {
        let r = shape.rect;
        (shape.layer, r.x0, r.y0, r.x1, r.y1, shape.net)
    }

    fn shapes_out(shapes: Vec<devices::Shape>) -> Vec<ShapeOut> {
        shapes.into_iter().map(shape_out).collect()
    }

    /// An iterable's `Shape`s, their layers and rectangles, without nets.
    fn shapes_of(shapes: &Bound<'_, PyAny>) -> PyResult<Vec<devices::Shape>> {
        let py = shapes.py();
        shapes
            .try_iter()?
            .map(|shape| {
                let shape = shape?;
                let layer: PyBackedStr = shape.getattr(intern!(py, "layer"))?.extract()?;
                let rect = rect(&shape.getattr(intern!(py, "rect"))?)?;
                Ok(devices::Shape::new(&layer, rect, ""))
            })
            .collect()
    }

    /// An iterable's strs.
    fn strs(items: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
        items.try_iter()?.map(|item| item?.extract()).collect()
    }

    /// A mapping's items, in its order, or none for None.
    fn items<'py>(
        mapping: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Vec<(String, Bound<'py, PyAny>)>> {
        let Some(mapping) = mapping else {
            return Ok(Vec::new());
        };
        if let Ok(dict) = mapping.cast::<PyDict>() {
            return dict
                .iter()
                .map(|(key, value)| Ok((key.extract()?, value)))
                .collect();
        }
        mapping
            .call_method0(intern!(mapping.py(), "items"))?
            .try_iter()?
            .map(|item| {
                let (key, value): (String, Bound<'py, PyAny>) = item?.extract()?;
                Ok((key, value))
            })
            .collect()
    }

    /// A mapping of strs to ints, in its order.
    fn figures(mapping: &Bound<'_, PyAny>) -> PyResult<Vec<(String, i64)>> {
        items(Some(mapping))?
            .into_iter()
            .map(|(key, value)| Ok((key, value.extract()?)))
            .collect()
    }

    /// A row's `Group`, of its MOSFET's fields that the drawing reads.
    fn group_of(group: &Bound<'_, PyAny>) -> PyResult<Group> {
        let py = group.py();
        let mosfet = group.getattr(intern!(py, "mosfet"))?;
        let net = |name: &Bound<'_, pyo3::types::PyString>| -> PyResult<String> {
            mosfet.getattr(name)?.extract()
        };
        Ok(Group {
            device: group.getattr(intern!(py, "device"))?.extract()?,
            d: net(intern!(py, "d"))?,
            g: net(intern!(py, "g"))?,
            s: net(intern!(py, "s"))?,
            b: net(intern!(py, "b"))?,
            cell: net(intern!(py, "cell"))?,
            device_class: net(intern!(py, "device_class"))?,
            polarity: mosfet.getattr(intern!(py, "polarity"))?.extract()?,
            width: mosfet.getattr(intern!(py, "finger_width_nm"))?.extract()?,
            length: mosfet.getattr(intern!(py, "length_nm"))?.extract()?,
            fingers: group.getattr(intern!(py, "fingers"))?.extract()?,
            flipped: group.getattr(intern!(py, "flipped"))?.is_truthy()?,
            dummy: group.getattr(intern!(py, "dummy"))?.is_truthy()?,
            matched: group.getattr(intern!(py, "matched"))?.is_truthy()?,
        })
    }

    /// mos.py's `Dimensions`, by its fields.
    fn dimensions_of(d: &Bound<'_, PyAny>) -> PyResult<devices::mos::Dimensions> {
        let py = d.py();
        let int = |name: &Bound<'_, pyo3::types::PyString>| -> PyResult<i64> {
            d.getattr(name)?.extract()
        };
        Ok(devices::mos::Dimensions {
            contact: int(intern!(py, "contact"))?,
            contact_to_gate: int(intern!(py, "contact_to_gate"))?,
            diff_sides: int(intern!(py, "diff_sides"))?,
            diff_ends: int(intern!(py, "diff_ends"))?,
            straps: strs(&d.getattr(intern!(py, "straps"))?)?,
            strap_widths: figures(&d.getattr(intern!(py, "strap_widths"))?)?,
            shared: int(intern!(py, "shared"))?,
            end: int(intern!(py, "end"))?,
            gap: int(intern!(py, "gap"))?,
            room: figures(&d.getattr(intern!(py, "room"))?)?,
        })
    }

    fn dimensions_out(d: devices::mos::Dimensions) -> DimensionsOut {
        (
            d.contact,
            d.contact_to_gate,
            d.diff_sides,
            d.diff_ends,
            d.straps,
            d.strap_widths,
            d.shared,
            d.end,
            d.gap,
            d.room,
        )
    }

    fn drawing_out(drawing: devices::passives::Drawing) -> DrawingOut {
        (
            shapes_out(drawing.shapes),
            drawing
                .terminals
                .into_iter()
                .map(|t| (t.device, t.name, shape_out(t.shape), t.matched))
                .collect(),
            drawing.turnable,
            drawing.clearance,
        )
    }

    /// Python's error for one of the drawing's: a rule's as `Tech` raises
    /// it, a row's or the passives' as the caller's `mos_error` or
    /// `passives_error`, and Python's own as Python raised them.
    fn drawn(
        tech: &Bound<'_, Tech>,
        mos_error: Option<&Bound<'_, PyType>>,
        passives_error: Option<&Bound<'_, PyType>>,
        failure: devices::Error,
    ) -> PyErr {
        let own = |error: Option<&Bound<'_, PyType>>, message: String| match error {
            Some(error) => PyErr::from_type(error.clone(), message),
            None => PyValueError::new_err(message),
        };
        match failure {
            devices::Error::Tech(failure) => tech.get().fail(tech.py(), failure),
            devices::Error::Mos(message) => own(mos_error, message),
            devices::Error::Passives(message) => own(passives_error, message),
            devices::Error::Key(key) => PyKeyError::new_err(key),
            devices::Error::KeyInt(key) => PyKeyError::new_err(key),
            devices::Error::Index(message) => PyIndexError::new_err(message),
            failure @ (devices::Error::Empty(_) | devices::Error::Value(_)) => {
                PyValueError::new_err(failure.to_string())
            }
        }
    }

    /// The largest array of cuts that fits in `region`
    /// (`primitives::cuts`): each cut's rectangle.
    #[pyfunction]
    fn cuts(
        tech: &Bound<'_, Tech>,
        cut: &str,
        region: &Bound<'_, PyAny>,
        space: Option<i64>,
    ) -> PyResult<Vec<RectOut>> {
        let region = rect(region)?;
        let found = devices::primitives::cuts(&tech.get().tech, cut, &region, "", space)
            .map_err(|e| drawn(tech, None, None, e))?;
        Ok(found.iter().map(|shape| rect_out(&shape.rect)).collect())
    }

    /// The smallest rectangle on `layer` that encloses `inner`
    /// (`primitives::enclose`).
    #[pyfunction]
    fn enclose(
        tech: &Bound<'_, Tech>,
        layer: &str,
        inner: &Bound<'_, PyAny>,
        horizontal: Option<bool>,
        area: bool,
    ) -> PyResult<RectOut> {
        let inner = shapes_of(inner)?;
        let found = devices::primitives::enclose(&tech.get().tech, layer, &inner, horizontal, area)
            .map_err(|e| drawn(tech, None, None, e))?;
        Ok(rect_out(&found))
    }

    /// By cut, the least enclosure by conductor (`via`'s `around`).
    fn around_of(around: Option<&Bound<'_, PyAny>>) -> PyResult<devices::primitives::Around> {
        items(around)?
            .into_iter()
            .map(|(cut, figures_of)| Ok((cut, figures(&figures_of)?)))
            .collect()
    }

    /// A stack of cuts at (x, y) from `bottom` up to `top`
    /// (`primitives::via`): each shape's layer and rectangle, the cuts then
    /// the pads.
    #[pyfunction]
    #[pyo3(signature = (tech, bottom, top, x, y, horizontal, landed, regions, around, centers))]
    #[allow(clippy::too_many_arguments)]
    fn via(
        tech: &Bound<'_, Tech>,
        bottom: &str,
        top: &str,
        x: i64,
        y: i64,
        horizontal: Option<&Bound<'_, PyAny>>,
        landed: &Bound<'_, PyAny>,
        regions: Option<&Bound<'_, PyAny>>,
        around: Option<&Bound<'_, PyAny>>,
        centers: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Vec<NetlessOut>> {
        let stack = Stack {
            horizontal: items(horizontal)?
                .into_iter()
                .map(|(layer, along)| Ok((layer, along.is_truthy()?)))
                .collect::<PyResult<_>>()?,
            landed: strs(landed)?,
            regions: items(regions)?
                .into_iter()
                .map(|(cut, region)| Ok((cut, rect(&region)?)))
                .collect::<PyResult<_>>()?,
            around: around_of(around)?,
            centers: items(centers)?
                .into_iter()
                .map(|(cut, point)| Ok((cut, point.extract()?)))
                .collect::<PyResult<_>>()?,
        };
        let found = devices::primitives::via(&tech.get().tech, bottom, top, x, y, "", &stack)
            .map_err(|e| drawn(tech, None, None, e))?;
        Ok(found
            .into_iter()
            .map(|s| (s.layer, s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1))
            .collect())
    }

    /// For `via`'s `regions`, each cut's (`primitives::row_regions`).
    #[pyfunction]
    fn row_regions(
        tech: &Bound<'_, Tech>,
        bottom: &str,
        top: &str,
        cuts: i64,
        along: &str,
        around: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Vec<(String, RectOut)>> {
        let around = around_of(around)?;
        let found =
            devices::primitives::row_regions(&tech.get().tech, bottom, top, cuts, along, &around)
                .map_err(|e| drawn(tech, None, None, e))?;
        Ok(found
            .into_iter()
            .map(|(cut, rect)| (cut, rect_out(&rect)))
            .collect())
    }

    /// How far an array of `cut`'s cuts stands within its pads' region
    /// (`primitives::array_inset`).
    #[pyfunction]
    fn array_inset(
        tech: &Bound<'_, Tech>,
        cut: &str,
        layers: &Bound<'_, PyAny>,
        around: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<i64> {
        let layers = strs(layers)?;
        let layers: Vec<&str> = layers.iter().map(String::as_str).collect();
        let around = match around {
            Some(around) => Some(figures(around)?),
            None => None,
        };
        let found =
            devices::primitives::array_inset(&tech.get().tech, cut, &layers, around.as_deref());
        found.map_err(|e| drawn(tech, None, None, e))
    }

    /// The pad on `layer` around one `cut` in a wire
    /// (`primitives::via_pad`).
    #[pyfunction]
    fn via_pad(
        tech: &Bound<'_, Tech>,
        layer: &str,
        cut: &str,
        horizontal: bool,
    ) -> PyResult<RectOut> {
        let found = devices::primitives::via_pad(&tech.get().tech, layer, cut, horizontal)
            .map_err(|e| drawn(tech, None, None, e))?;
        Ok(rect_out(&found))
    }

    /// The pitches of rows of gates `length` long (`mos::dimensions`).
    #[pyfunction]
    fn dimensions(
        tech: &Bound<'_, Tech>,
        least_rows: &Bound<'_, PyAny>,
        mos_error: &Bound<'_, PyType>,
        length: i64,
    ) -> PyResult<DimensionsOut> {
        let least = least(least_rows)?;
        let found = devices::mos::dimensions(&tech.get().tech, least, length)
            .map_err(|e| drawn(tech, Some(mos_error), None, e))?;
        Ok(dimensions_out(found))
    }

    /// The two items of any iterable, as Python's `a, b = item` unpacks it.
    fn pair<'py>(item: &Bound<'py, PyAny>) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
        let found = item.try_iter()?.take(3).collect::<PyResult<Vec<_>>>()?;
        let count = found.len();
        match <[Bound<'py, PyAny>; 2]>::try_from(found) {
            Ok([a, b]) => Ok((a, b)),
            Err(_) if count > 2 => Err(PyValueError::new_err(
                "too many values to unpack (expected 2)",
            )),
            Err(_) => Err(PyValueError::new_err(format!(
                "not enough values to unpack (expected 2, got {count})"
            ))),
        }
    }

    fn int(item: &Bound<'_, PyAny>, name: &Bound<'_, pyo3::types::PyString>) -> PyResult<i64> {
        item.getattr(name)?.extract()
    }

    fn text(item: &Bound<'_, PyAny>, name: &Bound<'_, pyo3::types::PyString>) -> PyResult<String> {
        item.getattr(name)?.extract()
    }

    /// A row of resistors, each a name and its `PdkResistor`
    /// (`passives::resistors`).
    #[pyfunction]
    #[allow(clippy::too_many_arguments)]
    fn resistors(
        tech: &Bound<'_, Tech>,
        least_rows: &Bound<'_, PyAny>,
        mos_error: &Bound<'_, PyType>,
        passives_error: &Bound<'_, PyType>,
        devices: &Bound<'_, PyAny>,
        flipped: &Bound<'_, PyAny>,
        matched: &Bound<'_, PyAny>,
    ) -> PyResult<DrawingOut> {
        let py = tech.py();
        let least = least(least_rows)?;
        let devices = devices
            .try_iter()?
            .map(|item| {
                let (name, device) = pair(&item?)?;
                let name: String = name.extract()?;
                let resistor = Resistor {
                    a: text(&device, intern!(py, "a"))?,
                    b: text(&device, intern!(py, "b"))?,
                    body: text(&device, intern!(py, "body"))?,
                    cell: text(&device, intern!(py, "cell"))?,
                    width: int(&device, intern!(py, "width_nm"))?,
                    length: int(&device, intern!(py, "length_nm"))?,
                    multiplier: int(&device, intern!(py, "multiplier"))?,
                };
                Ok((name, resistor))
            })
            .collect::<PyResult<Vec<_>>>()?;
        let (flipped, matched) = (strs(flipped)?, strs(matched)?);
        let found = devices::passives::resistors(
            &tech.get().tech,
            least,
            &devices,
            &flipped,
            &[],
            &matched,
        )
        .map_err(|e| drawn(tech, Some(mos_error), Some(passives_error), e))?;
        Ok(drawing_out(found))
    }

    fn capacitor_of(device: &Bound<'_, PyAny>) -> PyResult<Capacitor> {
        let py = device.py();
        Ok(Capacitor {
            a: text(device, intern!(py, "a"))?,
            b: text(device, intern!(py, "b"))?,
            cell: text(device, intern!(py, "cell"))?,
            width: int(device, intern!(py, "width_nm"))?,
            length: int(device, intern!(py, "length_nm"))?,
            multiplier: int(device, intern!(py, "multiplier"))?,
        })
    }

    /// Capacitor `name`, its `PdkCapacitor` (`passives::capacitor`).
    #[pyfunction]
    fn capacitor(
        tech: &Bound<'_, Tech>,
        passives_error: &Bound<'_, PyType>,
        name: &str,
        device: &Bound<'_, PyAny>,
        contacts: &str,
    ) -> PyResult<DrawingOut> {
        let device = capacitor_of(device)?;
        let found = devices::passives::capacitor(&tech.get().tech, name, &device, contacts)
            .map_err(|e| drawn(tech, None, Some(passives_error), e))?;
        Ok(drawing_out(found))
    }

    /// One of capacitor `name`'s multipliers on a bottom plate of its own
    /// (`passives::capacitor_unit`).
    #[pyfunction]
    fn capacitor_unit(
        tech: &Bound<'_, Tech>,
        passives_error: &Bound<'_, PyType>,
        name: &str,
        device: &Bound<'_, PyAny>,
    ) -> PyResult<DrawingOut> {
        let device = capacitor_of(device)?;
        let found = devices::passives::capacitor_unit(&tech.get().tech, name, &device)
            .map_err(|e| drawn(tech, None, Some(passives_error), e))?;
        Ok(drawing_out(found))
    }

    /// Diode `name`, its `PdkDiode` (`passives::diode`).
    #[pyfunction]
    fn diode(
        tech: &Bound<'_, Tech>,
        least_rows: &Bound<'_, PyAny>,
        mos_error: &Bound<'_, PyType>,
        passives_error: &Bound<'_, PyType>,
        name: &str,
        device: &Bound<'_, PyAny>,
    ) -> PyResult<DrawingOut> {
        let py = tech.py();
        let least = least(least_rows)?;
        let device = Diode {
            a: text(device, intern!(py, "a"))?,
            c: text(device, intern!(py, "c"))?,
            cell: text(device, intern!(py, "cell"))?,
            width: int(device, intern!(py, "width_nm"))?,
            length: int(device, intern!(py, "length_nm"))?,
        };
        let found = devices::passives::diode(&tech.get().tech, least, name, &device)
            .map_err(|e| drawn(tech, Some(mos_error), Some(passives_error), e))?;
        Ok(drawing_out(found))
    }

    /// `drawing`, a passives.py `Drawing`, its shapes, terminals,
    /// turning and clearance read, with its heads widened
    /// (`passives::with_matched_heads`).
    #[pyfunction]
    fn with_matched_heads(
        tech: &Bound<'_, Tech>,
        drawing: &Bound<'_, PyAny>,
        least: bool,
    ) -> PyResult<DrawingOut> {
        let py = drawing.py();
        let shape = |s: &Read| devices::Shape::new(&s.layer, s.rect, &s.net);
        let shapes = read(&drawing.getattr(intern!(py, "shapes"))?)?
            .iter()
            .map(shape)
            .collect();
        let terminals = drawing
            .getattr(intern!(py, "terminals"))?
            .try_iter()?
            .map(|t| {
                let t = t?;
                let given = PyTuple::new(py, [t.getattr(intern!(py, "shape"))?])?;
                let found = read(given.as_any())?;
                Ok(devices::passives::Terminal {
                    device: t.getattr(intern!(py, "device"))?.extract()?,
                    name: t.getattr(intern!(py, "name"))?.extract()?,
                    shape: shape(&found[0]),
                    matched: t.getattr(intern!(py, "matched"))?.extract()?,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let drawing = devices::passives::Drawing {
            shapes,
            terminals,
            turnable: drawing.getattr(intern!(py, "turnable"))?.extract()?,
            clearance: drawing.getattr(intern!(py, "clearance"))?.extract()?,
        };
        let found = devices::passives::with_matched_heads(&tech.get().tech, drawing, least)
            .map_err(|e| drawn(tech, None, None, e))?;
        Ok(drawing_out(found))
    }

    /// A `Shape` as the joined pieces compare it (`::joined::Shape`).
    fn joined_shape(shape: &Bound<'_, PyAny>) -> PyResult<::joined::Shape> {
        let py = shape.py();
        Ok(::joined::Shape {
            layer: shape.getattr(intern!(py, "layer"))?.extract()?,
            rect: rect(&shape.getattr(intern!(py, "rect"))?)?,
            net: shape.getattr(intern!(py, "net"))?.extract()?,
            relaxed_strip: shape.getattr(intern!(py, "relaxed_strip"))?.extract()?,
        })
    }

    /// The pieces of a layer's conductors of one net, as shapes are added
    /// (`::joined::Joined`), on the rules of `tech`, which say which layers
    /// conduct; with the `Shape`s that were added, which it returns.
    #[pyclass]
    struct Joined {
        joined: ::joined::Joined,
        tech: Py<Tech>,
        shapes: Vec<Py<PyAny>>,
    }

    #[pymethods]
    impl Joined {
        #[new]
        fn new(tech: Py<Tech>) -> Self {
            Joined {
                joined: ::joined::Joined::default(),
                tech,
                shapes: Vec::new(),
            }
        }

        /// Adds `shape`, unless it is one of them or isn't a conductor's.
        fn add(&mut self, shape: &Bound<'_, PyAny>) -> PyResult<()> {
            let read = joined_shape(shape)?;
            let conductor = self.tech.get().tech.is_conductor(&read.layer);
            if self.joined.add(read, conductor).is_some() {
                self.shapes.push(shape.clone().unbind());
            }
            Ok(())
        }

        /// The `Shape` that stands for `shape`'s piece, the same for each
        /// of its shapes; `shape` itself if it isn't one of them.
        fn piece(&mut self, py: Python<'_>, shape: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
            let asked = joined_shape(shape)?;
            Ok(match self.joined.piece(&asked) {
                Some(root) if self.joined.shape(root) != &asked => self.shapes[root].clone_ref(py),
                _ => shape.clone().unbind(),
            })
        }
    }

    // The devices' pieces that the layout's action and its checks run, each
    // a crate of devices/ (proposals/layout_in_rust.md, step 3): the circuit
    // as drawn, its cells' dummies added and its turned capacitors swapped
    // (`dummies`), which dummies.py calls, the devices that a cell turns a
    // quarter, by module (`turned::by_module`), which turned.py calls, and
    // the passives' strips and plates (`passive_shapes`), which
    // passive_shapes.py calls. As the readers above, each takes exactly the
    // types that its Python states, the
    // cells', circuit's and PDK's messages among them, each only as
    // protobuf's serializer writes it, but for `turned_by_module`, which reads
    // a library's names and turned records directly, for the drawing's
    // speed, as turned.py says; and refuses any other with a TypeError that
    // names its type, calling nothing of the value that it refuses; names are
    // valid Unicode text, and lengths ints of 64 bits.

    /// circuit_pb2's message class `name`.
    fn circuit_class<'py>(py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyType>> {
        Ok(py
            .import(intern!(py, "ledare.circuit.circuit_pb2"))?
            .getattr(name)?
            .cast_into::<PyType>()?)
    }

    /// `value`, exactly a message of `class`, decoded from the bytes that
    /// it serializes to, or None where it is another value. The bytes must
    /// be protobuf's serializer's own, as every message of Ledare's is: they
    /// decode and encode back to themselves, which a field of another wire
    /// type, a non-canonical encoding and any field that the Rust message
    /// can't hold as it was don't, and a ValueError naming `what` refuses
    /// any other, so that no field is dropped or read otherwise than Python
    /// held it.
    fn exact_message<M: Message>(
        value: &Bound<'_, PyAny>,
        class: &Bound<'_, PyType>,
        what: &str,
    ) -> PyResult<Option<M>> {
        if !value.is_exact_instance(class) {
            return Ok(None);
        }
        let bytes: Vec<u8> = value
            .call_method0(intern!(value.py(), "SerializeToString"))?
            .extract()?;
        let decoded = M::decode_from_slice(&bytes).ok();
        match decoded {
            Some(message) if message.encode_to_vec() == bytes => Ok(Some(message)),
            _ => Err(PyValueError::new_err(format!(
                "{what}'s bytes don't decode and encode back to themselves, as \
                 protobuf's serializer writes them"
            ))),
        }
    }

    /// `dummies`, exactly a dict of str to list of circuit_pb2's `Device`:
    /// each module's name and its cell's dummies, in its order.
    fn dummies_by_module(
        dummies: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(String, Vec<circuit_rust_proto::ledare::Device>)>> {
        const WHAT: &str = "dummies must be a dict of str to list of Device";
        let class = circuit_class(dummies.py(), "Device")?;
        exact_items(dummies, WHAT, |key, devices| {
            if !devices.is_exact_instance_of::<PyList>() {
                return Err(PyTypeError::new_err(format!(
                    "{WHAT}, not one that maps {key} to a value of type {}",
                    type_name(devices)?
                )));
            }
            devices
                .try_iter()?
                .map(|device| {
                    let device = device?;
                    exact_message(&device, &class, &format!("dummies[{key}]'s Device"))?.ok_or_else(
                        || {
                            PyTypeError::new_err(format!(
                                "{WHAT}, not one that maps {key} to a list holding a value \
                             of type {}",
                                type_name(&device).unwrap_or_default()
                            ))
                        },
                    )
                })
                .collect()
        })
    }

    /// `turned`, None or exactly a dict of str to frozenset of str: each
    /// module's name and the devices that its cell turns a quarter.
    fn turned_argument(turned: &Bound<'_, PyAny>) -> PyResult<Vec<(String, Vec<String>)>> {
        const WHAT: &str = "turned must be None or a dict of str to frozenset of str";
        if turned.is_none() {
            return Ok(Vec::new());
        }
        exact_items(turned, WHAT, |key, devices| {
            if !devices.is_exact_instance_of::<pyo3::types::PyFrozenSet>() {
                return Err(PyTypeError::new_err(format!(
                    "{WHAT}, not one that maps {key} to a value of type {}",
                    type_name(devices)?
                )));
            }
            devices
                .try_iter()?
                .map(|name| {
                    let name = name?;
                    if !name.is_exact_instance_of::<PyString>() {
                        return Err(PyTypeError::new_err(format!(
                            "{WHAT}, not one that maps {key} to a frozenset holding a \
                             value of type {}",
                            type_name(&name)?
                        )));
                    }
                    unicode_text(name.cast::<PyString>()?)
                })
                .collect()
        })
    }

    /// `package` as drawn: each module's netlist with its cell's `dummies`
    /// added and the MIM capacitors that `turned` names for it swapped, a
    /// new circuit_pb2 `Package` (`dummies::drawn`); a ValueError of a
    /// module that the circuit hasn't, or of a dummy named as a device or
    /// an instance of its module.
    #[pyfunction]
    fn dummies_drawn<'py>(
        package: &Bound<'py, PyAny>,
        dummies: &Bound<'py, PyAny>,
        turned: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let py = package.py();
        let class = circuit_class(py, "Package")?;
        let Some(given) =
            exact_message::<circuit_rust_proto::ledare::Package>(package, &class, "package")?
        else {
            return Err(PyTypeError::new_err(format!(
                "package must be a Package, not {}",
                type_name(package)?
            )));
        };
        let (dummies, turned) = (dummies_by_module(dummies)?, turned_argument(turned)?);
        let dummies: Vec<(&str, &[circuit_rust_proto::ledare::Device])> = (dummies.iter())
            .map(|(name, devices)| (name.as_str(), &devices[..]))
            .collect();
        let named: Vec<Vec<&str>> = (turned.iter())
            .map(|(_, devices)| devices.iter().map(String::as_str).collect())
            .collect();
        let turned: Vec<(&str, &[&str])> = (turned.iter().zip(&named))
            .map(|((name, _), devices)| (name.as_str(), &devices[..]))
            .collect();
        let drawn = ::dummies::drawn(&given, &dummies, &turned)
            .map_err(|::dummies::Refusal(words)| PyValueError::new_err(words))?;
        class.call_method1(
            intern!(py, "FromString"),
            (pyo3::types::PyBytes::new(py, &drawn.encode_to_vec()),),
        )
    }

    /// The class `name` of the module `module`, which the devices' pieces
    /// take exactly.
    fn class_of<'py>(py: Python<'py>, module: &str, name: &str) -> PyResult<Bound<'py, PyType>> {
        Ok(py.import(module)?.getattr(name)?.cast_into::<PyType>()?)
    }

    /// `value`, exactly a message of the class `name` of `module`, decoded;
    /// any other a TypeError that `what` names.
    fn message_argument<M: Message>(
        value: &Bound<'_, PyAny>,
        module: &str,
        name: &str,
        what: &str,
    ) -> PyResult<M> {
        let class = class_of(value.py(), module, name)?;
        exact_message(value, &class, what)?.ok_or_else(|| {
            PyTypeError::new_err(format!(
                "{what} must be a {name}, not {}",
                type_name(value).unwrap_or_default()
            ))
        })
    }

    /// The devices that each cell of `library`, exactly a cell_pb2
    /// `Library`, turns a quarter in its own frame, by the module that the
    /// cell lays out, each a frozenset (`turned::by_module`): each cell's
    /// name and turned records read as the Python read them, not the
    /// library's shapes.
    #[pyfunction]
    fn turned_by_module<'py>(library: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyDict>> {
        let py = library.py();
        let class = class_of(py, "ledare.layout.cell_pb2", "Library")?;
        if !library.is_exact_instance(&class) {
            return Err(PyTypeError::new_err(format!(
                "library must be a Library, not {}",
                type_name(library)?
            )));
        }
        let mut cells: Vec<(String, Option<Vec<String>>)> = Vec::new();
        for cell in library.getattr(intern!(py, "cells"))?.try_iter()? {
            let cell = cell?;
            let name: String = cell.getattr(intern!(py, "name"))?.extract()?;
            let devices = if cell
                .call_method1(intern!(py, "HasField"), ("geometry",))?
                .is_truthy()?
            {
                let geometry = cell.getattr(intern!(py, "geometry"))?;
                let turned = geometry.getattr(intern!(py, "turned"))?;
                Some(
                    turned
                        .try_iter()?
                        .map(|t| t?.getattr(intern!(py, "device"))?.extract::<String>())
                        .collect::<PyResult<Vec<_>>>()?,
                )
            } else {
                None
            };
            cells.push((name, devices));
        }
        let read: Vec<(&str, Option<Vec<&str>>)> = (cells.iter())
            .map(|(name, devices)| {
                let devices = devices
                    .as_ref()
                    .map(|d| d.iter().map(String::as_str).collect());
                (name.as_str(), devices)
            })
            .collect();
        let found = PyDict::new(py);
        for (name, devices) in ::turned::by_module(&read) {
            found.set_item(name, pyo3::types::PyFrozenSet::new(py, &devices)?)?;
        }
        Ok(found)
    }

    /// What passive_shapes.py's bindings read of their arguments, in a module
    /// of their own, so that their names stand apart from other bindings'.
    mod passive_reading {
        use super::*;

        /// Pairs of layers' names: a resistor layout's body and head, or a
        /// capacitor layout's plate and bottom.
        pub(super) type LayerPairs = Vec<(String, String)>;

        /// The resistor layouts' body and head layers and the capacitor
        /// layouts' plate and bottom layers of `rules`, exactly a pdk_pb2
        /// `LayoutRules`, as protobuf's serializer writes it.
        pub(super) fn layers(rules: &Bound<'_, PyAny>) -> PyResult<(LayerPairs, LayerPairs)> {
            let rules: pdk_rust_proto::ledare::LayoutRules =
                message_argument(rules, "ledare.pdk.pdk_pb2", "LayoutRules", "rules")?;
            let resistors = (rules.resistors.iter())
                .map(|r| (r.body.clone(), r.head.clone()))
                .collect();
            let capacitors = (rules.capacitors.iter())
                .map(|c| (c.plate.clone(), c.bottom.clone()))
                .collect();
            Ok((resistors, capacitors))
        }

        /// `shapes`, exactly a list or a tuple of exactly `Shape`s, read whole,
        /// as the passives' shapes read them.
        pub(super) fn shapes(shapes: &Bound<'_, PyAny>) -> PyResult<Vec<Read>> {
            if !shapes.is_exact_instance_of::<PyList>()
                && !shapes.is_exact_instance_of::<PyTuple>()
                && shapes.cast::<cells::PyShapes>().is_err()
            {
                return Err(PyTypeError::new_err(format!(
                    "shapes must be a list or a tuple of Shapes, not {}",
                    type_name(shapes)?
                )));
            }
            exact_shapes(shapes, "shapes")
        }

        pub(super) fn view(read: &[Read]) -> Vec<::passive_shapes::Shape<'_>> {
            (read.iter())
                .map(|r| ::passive_shapes::Shape {
                    layer: &r.layer,
                    rect: r.rect,
                    net: &r.net,
                })
                .collect()
        }

        pub(super) fn borrowed(pairs: &[(String, String)]) -> Vec<(&str, &str)> {
            (pairs.iter())
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect()
        }
    }

    /// Each strip of `shapes` by the resistor layouts of `rules`, a
    /// passive_shapes `Strip` each, and each other body, by its index, with
    /// what is wrong with it (`passive_shapes::strips`).
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn passive_strips<'py>(
        shapes: &Bound<'py, PyAny>,
        rules: &Bound<'py, PyAny>,
    ) -> PyResult<(Vec<Bound<'py, PyAny>>, Vec<(usize, String)>)> {
        let py = shapes.py();
        let read = passive_reading::shapes(shapes)?;
        let (resistors, _) = passive_reading::layers(rules)?;
        let (found, problems) = ::passive_shapes::strips(
            &passive_reading::view(&read),
            &passive_reading::borrowed(&resistors),
        );
        let class = class_of(py, "ledare.layout.passive_shapes", "Strip")?;
        let found = (found.into_iter())
            .map(|s| {
                class.call1((
                    s.body,
                    s.direction.word(),
                    PyTuple::new(py, s.start)?,
                    PyTuple::new(py, s.end)?,
                ))
            })
            .collect::<PyResult<Vec<_>>>()?;
        Ok((found, problems))
    }

    /// Each MIM capacitor's top plate of `shapes` by the capacitor layouts
    /// of `rules`, a passive_shapes `Plate` each, and each other top plate,
    /// by its index, with what is wrong with it (`passive_shapes::plates`).
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn passive_plates<'py>(
        shapes: &Bound<'py, PyAny>,
        rules: &Bound<'py, PyAny>,
    ) -> PyResult<(Vec<Bound<'py, PyAny>>, Vec<(usize, String)>)> {
        let py = shapes.py();
        let read = passive_reading::shapes(shapes)?;
        let (_, capacitors) = passive_reading::layers(rules)?;
        let (found, problems) = ::passive_shapes::plates(
            &passive_reading::view(&read),
            &passive_reading::borrowed(&capacitors),
        );
        let class = class_of(py, "ledare.layout.passive_shapes", "Plate")?;
        let found = (found.into_iter())
            .map(|p| class.call1((p.top, PyTuple::new(py, p.bottoms)?)))
            .collect::<PyResult<Vec<_>>>()?;
        Ok((found, problems))
    }

    // The same metal's gates (`techniques::matched_gates::drawn_gates`),
    // which techniques.py's `drawn_gates` calls: of exactly the types that
    // techniques.py states, lists or tuples of `Shape`s or a cell's `Shapes`
    // as a cell's drawings, statements.py's `SameMetal` by its fields, and a
    // dict of str to the circuit's `Mosfet`s as protobuf's serializer writes
    // them; refused otherwise with a TypeError that names its type, read
    // whole before the check. The statement's own check is asked as the
    // Python's `gates` asked it, for each drawing in its turn; and a shape's
    // names are read as text only where the Python read them so.

    /// What techniques.py's `drawn_gates` reads of its arguments, in a
    /// module of its own, so that its names stand apart from other
    /// bindings'.
    mod techniques_reading {
        use super::*;

        /// `value`, exactly a list or a tuple of exactly `Shape`s, or a
        /// cell's `Shapes`, as `what` names it, its items as they stand.
        pub(super) fn shape_list<'py>(
            value: &Bound<'py, PyAny>,
            what: &str,
        ) -> PyResult<Vec<Bound<'py, PyAny>>> {
            if let Some(items) = cells::shape_items(value) {
                return Ok(items);
            }
            if !value.is_exact_instance_of::<PyList>() && !value.is_exact_instance_of::<PyTuple>() {
                return Err(PyTypeError::new_err(format!(
                    "{what} must be a list or a tuple of Shapes, not {}",
                    type_name(value)?
                )));
            }
            value.try_iter()?.collect()
        }

        /// `devices` as `devices` reads them, each name as a key
        /// ([`name_key`]), as the Python's dict compared them with a
        /// statement's members, and the first name, in their order, that
        /// isn't valid Unicode, which a reading of them as text refuses
        /// (`unread_device`).
        #[allow(clippy::type_complexity)]
        pub(super) fn keyed_devices(
            value: &Bound<'_, PyAny>,
        ) -> PyResult<(
            Vec<(String, circuit_rust_proto::ledare::Mosfet)>,
            Option<Py<PyString>>,
        )> {
            const WHAT: &str = "devices must be a dict of str to Mosfet";
            let class = circuit_class(value.py(), "Mosfet")?;
            let mut unread: Option<Py<PyString>> = None;
            let read_key = |key: &Bound<'_, PyString>| {
                if unread.is_none() && key.to_str().is_err() {
                    unread = Some(key.clone().unbind());
                }
                name_key(key)
            };
            let found = exact_items_by(value, WHAT, read_key, |key, mosfet| {
                exact_message(mosfet, &class, &format!("devices[{key}]"))?.ok_or_else(|| {
                    PyTypeError::new_err(format!(
                        "{WHAT}, not one that maps {key} to a value of type {}",
                        type_name(mosfet).unwrap_or_default()
                    ))
                })
            })?;
            Ok((found, unread))
        }

        /// Of `keyed_devices`' first name that isn't valid Unicode, the
        /// error of reading it as text, as the base's `_core.gates` read
        /// the devices' names, after the statement, for each drawing.
        pub(super) fn unread_device(py: Python<'_>, unread: &Option<Py<PyString>>) -> PyResult<()> {
            match unread {
                Some(name) => name.bind(py).to_str().map(|_| ()),
                None => Ok(()),
            }
        }

        /// A check's refusal as Python raised it, a rule's error as `tech`'s
        /// rules raise it; only a check that reads `tech` refuses with one.
        pub(super) fn refused_by(
            tech: Option<&Bound<'_, Tech>>,
            refusal: ::techniques::Refusal<PyErr>,
        ) -> PyErr {
            match refusal {
                ::techniques::Refusal::Empty(empty) => PyValueError::new_err(empty.to_string()),
                ::techniques::Refusal::Index(words) => PyIndexError::new_err(words),
                ::techniques::Refusal::Raised(error) => error,
                ::techniques::Refusal::Value(words) => PyValueError::new_err(words),
                ::techniques::Refusal::Overflow => past_64_bits(),
                ::techniques::Refusal::Drawn(failure) => match tech {
                    Some(tech) => drawn(tech, None, None, failure),
                    None => {
                        PyRuntimeError::new_err("a rule's error of a check that reads no rules")
                    }
                },
                ::techniques::Refusal::UnreadableLayer(_)
                | ::techniques::Refusal::UnreadableNet(_) => {
                    PyRuntimeError::new_err("an unreadable name of a check that reads no names")
                }
                ::techniques::Refusal::Key(key) => PyKeyError::new_err(key),
                ::techniques::Refusal::Arithmetic(failure) => arithmetic(failure),
            }
        }

        /// A shape as the stated metal's checks read it: its layer's and
        /// its net's text, "" where it isn't valid Unicode, with whether it
        /// is (`layer_read`, `net_read`), its rectangle, whether G13 drew
        /// it as a relaxed strip, and its layer and net as Python held them,
        /// whose error a check's refusal of an unreadable name raises.
        pub(super) struct MetalRead<'py> {
            layer: String,
            layer_read: bool,
            rect: Rect,
            net: String,
            net_read: bool,
            relaxed_strip: bool,
            given_layer: Bound<'py, PyString>,
            pub(super) given_net: Bound<'py, PyString>,
            pub(super) given_rect: Bound<'py, PyAny>,
        }

        /// `value`, exactly a list or a tuple of exactly `Shape`s, or a
        /// cell's `Shapes`, which `what` names, each read, its names as
        /// text where they are valid Unicode and else left as Python held
        /// them, as the Python compared them and read no further.
        pub(super) fn metal_given<'py>(
            value: &Bound<'py, PyAny>,
            what: &str,
        ) -> PyResult<Vec<MetalRead<'py>>> {
            metal_given_on(value, what, |_| true)
        }

        /// `metal_given`'s shapes, of those whose layers `keep` keeps alone,
        /// by their layers' text, None of a layer that isn't valid Unicode,
        /// in their order, every shape's type checked: no other's names are
        /// read.
        pub(super) fn metal_given_on<'py>(
            value: &Bound<'py, PyAny>,
            what: &str,
            keep: impl Fn(Option<&str>) -> bool,
        ) -> PyResult<Vec<MetalRead<'py>>> {
            let py = value.py();
            let mut found = Vec::new();
            for shape in shape_list(value, what)? {
                let Ok(given) = shape.cast::<PyShape>() else {
                    return Err(PyTypeError::new_err(format!(
                        "{what} must be Shapes, not {}",
                        type_name(&shape)?
                    )));
                };
                let held = given.get();
                if !keep(held.layer.bind(py).to_str().ok()) {
                    continue;
                }
                found.push({
                    let (given_layer, given_net) =
                        (held.layer.bind(py).clone(), held.net.bind(py).clone());
                    let layer = given_layer.to_str().ok().map(str::to_owned);
                    let net = given_net.to_str().ok().map(str::to_owned);
                    MetalRead {
                        layer_read: layer.is_some(),
                        layer: layer.unwrap_or_default(),
                        rect: held.rect.get().rect,
                        net_read: net.is_some(),
                        net: net.unwrap_or_default(),
                        relaxed_strip: held.relaxed_strip,
                        given_layer,
                        given_net,
                        given_rect: held.rect.bind(py).clone().into_any(),
                    }
                });
            }
            Ok(found)
        }

        pub(super) fn metal_view<'a>(
            read: &'a [MetalRead<'_>],
        ) -> Vec<::techniques::stated_metal::Metal<'a>> {
            (read.iter())
                .map(|s| ::techniques::stated_metal::Metal {
                    layer: &s.layer,
                    rect: s.rect,
                    net: &s.net,
                    relaxed_strip: s.relaxed_strip,
                    layer_read: s.layer_read,
                    net_read: s.net_read,
                })
                .collect()
        }

        /// A stated metal's check's refusal as Python raised it: of a name
        /// that isn't valid Unicode, of a shape of `read`, the error of
        /// encoding it, as the Python's reading of it as text raised it.
        pub(super) fn metal_refused(
            tech: Option<&Bound<'_, Tech>>,
            read: &[&MetalRead<'_>],
            refusal: ::techniques::Refusal<PyErr>,
        ) -> PyErr {
            let encoded = |name: &Bound<'_, PyString>| match name.to_str() {
                Err(error) => error,
                Ok(_) => PyRuntimeError::new_err("a name refused as not Unicode that is"),
            };
            match refusal {
                ::techniques::Refusal::UnreadableLayer(i) => encoded(&read[i].given_layer),
                ::techniques::Refusal::UnreadableNet(i) => encoded(&read[i].given_net),
                other => refused_by(tech, other),
            }
        }

        /// `value`, exactly a list or a tuple of shape lists, each as
        /// `metal_given` reads one, which `what` names: a cell's drawings.
        pub(super) fn drawings_given<'py>(
            value: &Bound<'py, PyAny>,
            what: &str,
        ) -> PyResult<Vec<Vec<MetalRead<'py>>>> {
            listed(value, what)?
                .iter()
                .map(|drawing| metal_given(drawing, &format!("{what}' shapes")))
                .collect()
        }

        /// A `SameMetal`'s fields, exactly their types.
        pub(super) fn same_metal_fields(
            s: &Bound<'_, PyAny>,
        ) -> PyResult<::techniques::matched_gates::Stated> {
            let py = s.py();
            Ok(::techniques::matched_gates::Stated {
                members: keyed_names(
                    &s.getattr(intern!(py, "members"))?,
                    "a same metal's members",
                )?,
                coverage: exact_text(
                    &s.getattr(intern!(py, "coverage"))?,
                    "a same metal's coverage",
                )?,
            })
        }

        /// `value`, exactly a `SameMetal` whose fields are their types.
        pub(super) fn same_metal_one(
            value: &Bound<'_, PyAny>,
        ) -> PyResult<::techniques::matched_gates::Stated> {
            let class = class_named(value.py(), "SameMetal")?;
            if !value.is_exact_instance(&class) {
                return Err(PyTypeError::new_err(format!(
                    "statement must be a SameMetal, not {}",
                    type_name(value)?
                )));
            }
            same_metal_fields(value)
        }

        /// What a name's key writes a lone surrogate after, and itself
        /// before a NUL: the code point below the surrogates, so that keys
        /// sort as the strs do, by code point.
        const ESCAPE: char = '\u{D7FF}';

        /// `text`, valid Unicode, as a key ([`name_key`]): itself, but for
        /// U+D7FF, followed by a NUL.
        pub(super) fn escaped(text: &str) -> std::borrow::Cow<'_, str> {
            if text.contains(ESCAPE) {
                std::borrow::Cow::Owned(text.replace(ESCAPE, "\u{D7FF}\0"))
            } else {
                std::borrow::Cow::Borrowed(text)
            }
        }

        /// A name as a key that equals and sorts against another exactly as
        /// the strs do, as the Python compared them, of one that isn't valid
        /// Unicode too: its text, but for U+D7FF, followed by a NUL, and a
        /// lone surrogate, U+D7FF and the code point its offset above
        /// U+100000, which sort between U+D7FF and U+E000 as the surrogates
        /// do. `unkeyed` gives the str back, and of a problem's words, of
        /// keys and other valid text escaped, the str that the Python's
        /// f-string wrote.
        pub(super) fn name_key(name: &Bound<'_, PyString>) -> PyResult<String> {
            if let Ok(text) = name.to_str() {
                return Ok(escaped(text).into_owned());
            }
            let py = name.py();
            let encoded = name
                .call_method1(intern!(py, "encode"), ("utf-32-le", "surrogatepass"))?
                .cast_into::<pyo3::types::PyBytes>()?;
            let mut key = String::new();
            for unit in encoded.as_bytes().chunks_exact(4) {
                let point = u32::from_le_bytes([unit[0], unit[1], unit[2], unit[3]]);
                match char::from_u32(point) {
                    Some(ESCAPE) => key.extend([ESCAPE, '\0']),
                    Some(c) => key.push(c),
                    None => key.extend([
                        ESCAPE,
                        char::from_u32(0x10_0000 + point - 0xD800).unwrap_or(ESCAPE),
                    ]),
                }
            }
            Ok(key)
        }

        /// The str whose key, or words of keys, `key` is ([`name_key`]).
        pub(super) fn unkeyed<'py>(py: Python<'py>, key: &str) -> PyResult<Bound<'py, PyString>> {
            if !key.contains(ESCAPE) {
                return Ok(PyString::new(py, key));
            }
            let mut units: Vec<u8> = Vec::with_capacity(4 * key.len());
            let mut chars = key.chars();
            while let Some(c) = chars.next() {
                let point = match (c, c == ESCAPE) {
                    (_, false) => u32::from(c),
                    (_, true) => match chars.next() {
                        Some('\0') | None => u32::from(ESCAPE),
                        Some(offset) => u32::from(offset).wrapping_sub(0x10_0000 - 0xD800),
                    },
                };
                units.extend(point.to_le_bytes());
            }
            Ok(pyo3::types::PyBytes::new(py, &units)
                .call_method1(intern!(py, "decode"), ("utf-32-le", "surrogatepass"))?
                .cast_into::<PyString>()?)
        }

        /// `value`, exactly a tuple of exactly strs, each as a key
        /// ([`name_key`]).
        fn keyed_names(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<String>> {
            if !value.is_exact_instance_of::<PyTuple>() {
                return Err(PyTypeError::new_err(format!(
                    "{what} must be a tuple of strs, not {}",
                    type_name(value)?
                )));
            }
            (value.try_iter()?)
                .map(|name| exact_key(&name?, what))
                .collect()
        }

        /// `value`, exactly a str, as a key ([`name_key`]).
        fn exact_key(value: &Bound<'_, PyAny>, what: &str) -> PyResult<String> {
            if !value.is_exact_instance_of::<PyString>() {
                return Err(PyTypeError::new_err(format!(
                    "{what} must be a str, not {}",
                    type_name(value)?
                )));
            }
            name_key(value.cast::<PyString>()?)
        }
    }

    /// The shapes of `drawings`, each drawing's after the last's, then
    /// `metal`'s: the places by which a check refuses a name that isn't
    /// valid Unicode.
    fn techniques_flat<'a, 'py>(
        drawings: &'a [Vec<techniques_reading::MetalRead<'py>>],
        metal: &'a [techniques_reading::MetalRead<'py>],
    ) -> Vec<&'a techniques_reading::MetalRead<'py>> {
        drawings.iter().flatten().chain(metal).collect()
    }

    /// The gates of `statement`'s members among `drawings`, by member, each
    /// the very `Rect` of its shape (`techniques::matched_gates::drawn_gates`).
    #[pyfunction]
    fn techniques_drawn_gates<'py>(
        drawings: &Bound<'py, PyAny>,
        statement: &Bound<'py, PyAny>,
        mosfets: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let py = drawings.py();
        let given = techniques_reading::drawings_given(drawings, "drawings")?;
        let stated = techniques_reading::same_metal_one(statement)?;
        let (mosfets, unread) = techniques_reading::keyed_devices(mosfets)?;
        let views: Vec<_> = given
            .iter()
            .map(|d| techniques_reading::metal_view(d))
            .collect();
        let found =
            ::techniques::matched_gates::drawn_gates(&views, &stated, &mosfets, &mut || {
                same_metal(statement)?;
                techniques_reading::unread_device(py, &unread)
            })
            .map_err(|refusal| {
                techniques_reading::metal_refused(None, &techniques_flat(&given, &[]), refusal)
            })?;
        let held = PyDict::new(py);
        for (member, at) in found {
            let rects = PyList::new(
                py,
                at.into_iter().map(|(d, i)| given[d][i].given_rect.clone()),
            )?;
            held.set_item(techniques_reading::unkeyed(py, &member)?, rects)?;
        }
        Ok(held)
    }

    // The helpers that the routing lowering shares with the checks,
    // `Layout` and the pictures (proposals/done/lowering_in_rust.md,
    // "Helpers outside the package"): the crates `cornered`, which
    // connectivity.py calls, and `fingers`, which fingers.py calls.

    /// Where the merged metal of `rects`, one net's on a layer, meets
    /// itself corner to corner under `width` inside it or `space` outside
    /// it (`cornered::cornered`), in Python's order: each meeting's kind,
    /// distance and two points. Refused where KLayout, which `finish` ran
    /// before, refused, in its class and words, in its order: each
    /// rectangle's sides, as `Box(left, bottom, right, top)` takes them in
    /// 32 bits, then the width and then the space, as `width_check` and
    /// `space_check` take them, unsigned, in 32 bits.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn cornered(
        rects: &Bound<'_, PyAny>,
        width: &Bound<'_, PyAny>,
        space: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(&'static str, f64, (i64, i64), (i64, i64))>> {
        let mut read = Vec::new();
        for r in rects.try_iter()? {
            let r = r?;
            // Python read the four attributes before `Box` converted them.
            let given = [
                r.getattr(intern!(r.py(), "x0"))?,
                r.getattr(intern!(r.py(), "y0"))?,
                r.getattr(intern!(r.py(), "x1"))?,
                r.getattr(intern!(r.py(), "y1"))?,
            ];
            let mut sides = [0i64; 4];
            for (k, name) in ["left", "bottom", "right", "top"].into_iter().enumerate() {
                sides[k] = klayout_coordinate(&given[k], k + 1, name)?;
            }
            // KLayout's `Box` orders its sides, as truncation may meet them.
            read.push(Rect::new(
                sides[0].min(sides[2]),
                sides[1].min(sides[3]),
                sides[0].max(sides[2]),
                sides[1].max(sides[3]),
            ));
        }
        let width = klayout_distance(width, "width_check")?;
        let space = klayout_distance(space, "space_check")?;
        Ok(::cornered::cornered(&read, width, space)
            .into_iter()
            .map(|m| (kind_name(m.kind), m.distance, m.first, m.second))
            .collect())
    }

    /// An int's value modulo 2^64, as C reads it, of an int or a bool, of a
    /// subclass too, by the C API alone: no method of a subclass's is
    /// called, as none of KLayout's conversion was.
    fn masked(value: &Bound<'_, PyAny>) -> PyResult<u64> {
        // SAFETY: `value` is a live int, which the caller has checked, and
        // the call holds the GIL that `value`'s `Bound` holds.
        let found = unsafe { pyo3::ffi::PyLong_AsUnsignedLongLongMask(value.as_ptr()) };
        match PyErr::take(value.py()) {
            Some(error) => Err(error),
            None => Ok(found),
        }
    }

    /// A float's own double, by the C API alone, of a subclass too.
    fn double(value: &Bound<'_, pyo3::types::PyFloat>) -> f64 {
        value.value()
    }

    /// A float as C casts it to a 64-bit int, as KLayout's conversion does
    /// in the pinned wheels: truncated, saturating on ARM64 (NaN is zero),
    /// and NaN or one from 2^63 the least int on x86-64.
    fn cast(x: f64) -> i64 {
        if cfg!(target_arch = "aarch64") {
            x as i64
        } else if !(-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&x) {
            i64::MIN
        } else {
            x as i64
        }
    }

    /// A coordinate as KLayout's `Box(left, bottom, right, top)` reads its
    /// argument `#number` (`name`), a signed 32-bit int, or its error in
    /// KLayout's class and words: None as 0, an int or a bool by its value,
    /// a RuntimeError past 64 bits, a float truncated, refused past 2^63 as
    /// written with `%.12g`, and any other value refused as no int, read
    /// by the C API alone, calling no method of a subclass's.
    fn klayout_coordinate(value: &Bound<'_, PyAny>, number: usize, name: &str) -> PyResult<i64> {
        use pyo3::types::{PyFloat, PyInt};
        let argument = format!("for argument #{number} ('{name}') in Box.__init__");
        let read: i64 = if value.is_none() {
            0
        } else if value.is_instance_of::<PyInt>() {
            // SAFETY: as `masked`'s, of a live int.
            let found = unsafe { pyo3::ffi::PyLong_AsLongLong(value.as_ptr()) };
            if let Some(error) = PyErr::take(value.py()) {
                if !error.is_instance_of::<PyOverflowError>(value.py()) {
                    return Err(error);
                }
                return Err(PyRuntimeError::new_err(format!(
                    "OverflowError: int too big to convert {argument}"
                )));
            }
            found
        } else if let Ok(x) = value.cast::<PyFloat>() {
            let x = double(x);
            let most = 9_223_372_036_854_775_808.0_f64;
            if x > most {
                return Err(pyo3::exceptions::PyTypeError::new_err(format!(
                    "Value out of range: {}, max value is 9.22337203685e+18 {argument}",
                    python_format::format_general(x, 12)
                )));
            }
            if x < -most {
                return Err(pyo3::exceptions::PyTypeError::new_err(format!(
                    "Value out of range: {}, min value is -9.22337203685e+18 {argument}",
                    python_format::format_general(x, 12)
                )));
            }
            cast(x)
        } else {
            return Err(pyo3::exceptions::PyTypeError::new_err(format!(
                "Value cannot be converted to an integer {argument}"
            )));
        };
        klayout_range(read, number, name)
    }

    /// A coordinate `read` as KLayout's `Box(left, bottom, right, top)`
    /// takes its argument `#number` (`name`) once read: a signed 32-bit int,
    /// or a TypeError in KLayout's words past it.
    fn klayout_range(read: i64, number: usize, name: &str) -> PyResult<i64> {
        if i32::try_from(read).is_err() {
            let argument = format!("for argument #{number} ('{name}') in Box.__init__");
            let (bound, limit) = if read < 0 {
                ("min", i32::MIN)
            } else {
                ("max", i32::MAX)
            };
            return Err(pyo3::exceptions::PyTypeError::new_err(format!(
                "Value out of range: {read}, {bound} value is {limit} {argument}"
            )));
        }
        Ok(read)
    }

    /// A distance as KLayout's `Region.width_check` and `space_check` read
    /// their argument, an unsigned 32-bit int, or its TypeError in their
    /// words: None as 0, an int or a bool modulo 2^64, a float truncated, a
    /// negative one or one past 2^64 refused as written with `%.12g`, NaN
    /// as zero on ARM64 and 2^63 on x86-64, and any other value refused as
    /// no int, read by the C API alone, calling no method of a subclass's.
    fn klayout_distance(value: &Bound<'_, PyAny>, check: &str) -> PyResult<i64> {
        use pyo3::types::{PyFloat, PyInt};
        let refused = |words: String| {
            pyo3::exceptions::PyTypeError::new_err(format!(
                "{words} for argument #1 ('d') in Region.{check}"
            ))
        };
        let read: u64 = if value.is_none() {
            0
        } else if value.is_instance_of::<PyInt>() {
            masked(value)?
        } else if let Ok(x) = value.cast::<PyFloat>() {
            let x = double(x);
            // 2^64, the most that the conversion takes.
            let most = 18_446_744_073_709_551_616.0_f64;
            if x.is_nan() {
                if cfg!(target_arch = "aarch64") {
                    0
                } else {
                    1 << 63
                }
            } else if x < 0.0 {
                return Err(refused(format!(
                    "Value out of range: {}, min value is 0",
                    python_format::format_general(x, 12)
                )));
            } else if x > most {
                return Err(refused(format!(
                    "Value out of range: {}, max value is 1.84467440737e+19",
                    python_format::format_general(x, 12)
                )));
            } else if x == most {
                if cfg!(target_arch = "aarch64") {
                    u64::MAX
                } else {
                    0
                }
            } else {
                x as u64
            }
        } else {
            return Err(refused(
                "Value cannot be converted to an integer".to_string(),
            ));
        };
        if read > u64::from(u32::MAX) {
            return Err(refused(format!(
                "Value out of range: {read}, max value is {}",
                u32::MAX
            )));
        }
        Ok(read as i64)
    }

    /// A meeting's kind by connectivity.py's name.
    fn kind_name(kind: ::cornered::Kind) -> &'static str {
        match kind {
            ::cornered::Kind::Space => "space",
            ::cornered::Kind::Width => "width",
        }
    }

    /// What the fingers' recognition reads of a MOSFET: its nets, its
    /// polarity and its size.
    fn finger_mosfet(mosfet: &Bound<'_, PyAny>) -> PyResult<circuit_rust_proto::ledare::Mosfet> {
        let py = mosfet.py();
        let net = |name: &Bound<'_, pyo3::types::PyString>| -> PyResult<String> {
            mosfet.getattr(name)?.extract()
        };
        Ok(circuit_rust_proto::ledare::Mosfet {
            d: net(intern!(py, "d"))?,
            g: net(intern!(py, "g"))?,
            s: net(intern!(py, "s"))?,
            polarity: buffa::EnumValue::from(
                mosfet.getattr(intern!(py, "polarity"))?.extract::<i32>()?,
            ),
            finger_width_nm: mosfet.getattr(intern!(py, "finger_width_nm"))?.extract()?,
            length_nm: mosfet.getattr(intern!(py, "length_nm"))?.extract()?,
            ..Default::default()
        })
    }

    /// A mapping of names to MOSFETs, in its order.
    fn finger_mosfets(
        mosfets: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(String, circuit_rust_proto::ledare::Mosfet)>> {
        items(Some(mosfets))?
            .into_iter()
            .map(|(name, mosfet)| Ok((name, finger_mosfet(&mosfet)?)))
            .collect()
    }

    /// The channels among a cell's own `shapes` that are each a finger of
    /// one of `mosfets`, a mapping of names to MOSFETs, with the device of
    /// each, from the bottom left (`fingers::channels_at`): each device's
    /// name and the channel, the very `Rect` of its shape in `shapes`.
    #[pyfunction]
    fn finger_channels<'py>(
        shapes: &Bound<'py, PyAny>,
        mosfets: &Bound<'py, PyAny>,
    ) -> PyResult<Vec<(String, Bound<'py, PyAny>)>> {
        let py = shapes.py();
        let mut given = Vec::new();
        let mut read = Vec::new();
        for shape in shapes.try_iter()? {
            let shape = shape?;
            let object = shape.getattr(intern!(py, "rect"))?;
            read.push(Read {
                layer: shape.getattr(intern!(py, "layer"))?.extract()?,
                rect: rect(&object)?,
                net: shape.getattr(intern!(py, "net"))?.extract()?,
            });
            given.push(object);
        }
        let mosfets = finger_mosfets(mosfets)?;
        let found = ::fingers::channels_at(&self::shapes(&read), &mosfets);
        Ok(found
            .into_iter()
            .map(|(device, at)| (device, given[at].clone()))
            .collect())
    }

    /// What fingers.py's `fingers` reads of its arguments and gives back,
    /// in a module of its own, so that its names stand apart from other
    /// bindings'.
    mod fingers_reading {
        use super::*;

        /// A channel's side by fingers.py's `Side`.
        fn side_name(side: ::fingers::Side) -> &'static str {
            match side {
                ::fingers::Side::Left => "left",
                ::fingers::Side::Right => "right",
                ::fingers::Side::Bottom => "bottom",
                ::fingers::Side::Top => "top",
            }
        }

        /// The words of a gate's direction, fingers.py's `Direction`.
        fn direction_word(direction: ::fingers::Direction) -> &'static str {
            match direction {
                ::fingers::Direction::X => "x",
                ::fingers::Direction::Y => "y",
            }
        }

        /// The words of how a channel lies against the n-wells, geometry.py's
        /// `Within`.
        fn within_word(within: geometry::Within) -> &'static str {
            match within {
                geometry::Within::In => "in",
                geometry::Within::Out => "out",
                geometry::Within::Across => "across",
            }
        }

        /// A shape of `Cell.flat`'s, read: its path and its shape's layer,
        /// rectangle, net and scope, of those that the recognition reads
        /// alone: the layer of a shape of none of its layers is "", and so
        /// is the net of a shape whose net it doesn't read, and the scope of
        /// one whose scope it doesn't, each left as Python held it, unread,
        /// so that a name that no check reads refuses nothing.
        pub(super) struct FlatShape {
            path: String,
            layer: String,
            rect: Rect,
            net: String,
            scope: String,
        }

        /// The layer of a shape, where the recognition reads it: diffusion,
        /// poly, n-well or an implant. A str of another layer, which may
        /// hold what UTF-8 doesn't, is none of them.
        fn read_layer(layer: &Bound<'_, PyString>) -> Option<&'static str> {
            let layer = layer.to_str().ok()?;
            ["diff", "poly", "nwell"]
                .into_iter()
                .find(|l| *l == layer)
                .or_else(|| ["nplus", "pplus"].into_iter().find(|l| *l == layer))
        }

        /// Each of `Cell.flat`'s items, exactly a tuple of a str path and a
        /// `Shape`.
        pub(super) fn flat(cell: &Bound<'_, PyAny>) -> PyResult<Vec<FlatShape>> {
            let py = cell.py();
            (cell.call_method0(intern!(py, "flat"))?.try_iter()?)
                .map(|item| {
                    let item = item?;
                    let (path, shape): (Bound<'_, PyAny>, Bound<'_, PyAny>) = item.extract()?;
                    let path = exact_text(&path, "a shape's path")?;
                    let Ok(shape) = shape.cast::<PyShape>() else {
                        return Err(PyTypeError::new_err(format!(
                            "the cell's shapes must be Shapes, not {}",
                            type_name(&shape)?
                        )));
                    };
                    let held = shape.get();
                    let layer = read_layer(held.layer.bind(py));
                    // The nets of diffusion and poly, and the scopes of
                    // diffusion, are read; no other.
                    let net = match layer {
                        Some("diff" | "poly") => unicode_text(held.net.bind(py))?,
                        _ => String::new(),
                    };
                    let scope = match layer {
                        Some("diff") => unicode_text(held.scope.bind(py))?,
                        _ => String::new(),
                    };
                    Ok(FlatShape {
                        path,
                        layer: layer.unwrap_or("").to_owned(),
                        rect: held.rect.get().rect,
                        net,
                        scope,
                    })
                })
                .collect()
        }

        /// A cell of `Cell.walk`'s, read: its path, its name, whether it is
        /// drawn elsewhere, and, where it isn't, its dummies, each a
        /// circuit_pb2 `Device`, as protobuf's serializer writes it, by its
        /// name and its MOSFET, as the Python read `d.mosfet`.
        pub(super) struct Walked {
            path: String,
            name: String,
            external: bool,
            dummies: Vec<(String, circuit_rust_proto::ledare::Mosfet)>,
        }

        /// Each of `Cell.walk`'s items, exactly a tuple of a str path and a
        /// `Cell`.
        pub(super) fn walk(cell: &Bound<'_, PyAny>) -> PyResult<Vec<Walked>> {
            let py = cell.py();
            let cell_class = class_of(py, "ledare.layout.cell", "Cell")?;
            let device_class = circuit_class(py, "Device")?;
            (cell.call_method0(intern!(py, "walk"))?.try_iter()?)
                .map(|item| {
                    let item = item?;
                    let (path, placed): (Bound<'_, PyAny>, Bound<'_, PyAny>) = item.extract()?;
                    let path = exact_text(&path, "a cell's path")?;
                    if !placed.is_exact_instance(&cell_class) {
                        return Err(PyTypeError::new_err(format!(
                            "the cells must be Cells, not {}",
                            type_name(&placed)?
                        )));
                    }
                    let name = exact_text(&placed.getattr(intern!(py, "name"))?, "a cell's name")?;
                    let external = !placed.getattr(intern!(py, "external"))?.is_none();
                    let mut dummies = Vec::new();
                    if !external {
                        for device in placed.getattr(intern!(py, "dummies"))?.try_iter()? {
                            let device = device?;
                            let Some(device) = exact_message::<circuit_rust_proto::ledare::Device>(
                                &device,
                                &device_class,
                                "a dummy",
                            )?
                            else {
                                return Err(PyTypeError::new_err(format!(
                                    "a cell's dummies must be Devices, not {}",
                                    type_name(&device)?
                                )));
                            };
                            let mosfet = match device.kind {
                                Some(circuit_rust_proto::ledare::device::Kind::Mosfet(m)) => *m,
                                _ => Default::default(),
                            };
                            dummies.push((device.name, mosfet));
                        }
                    }
                    Ok(Walked {
                        path,
                        name,
                        external,
                        dummies,
                    })
                })
                .collect()
        }

        /// The circuit's modules, each its name and its MOSFETs, by name, in
        /// its devices' order.
        pub(super) fn modules(
            package: &circuit_rust_proto::ledare::Package,
        ) -> Vec<(&str, Vec<(String, circuit_rust_proto::ledare::Mosfet)>)> {
            use circuit_rust_proto::ledare::{device, module};
            (package.modules.iter())
                .map(|m| {
                    let mosfets = match &m.body {
                        Some(module::Body::Netlist(netlist)) => (netlist.devices.iter())
                            .filter_map(|d| match &d.kind {
                                Some(device::Kind::Mosfet(mosfet)) => {
                                    Some((d.name.clone(), (**mosfet).clone()))
                                }
                                _ => None,
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                    (m.name.as_str(), mosfets)
                })
                .collect()
        }

        /// The crate's flat shapes and cells, borrowed from what was read.
        pub(super) fn recognised(
            flat: &[FlatShape],
            walk: &[Walked],
            modules: &[(&str, Vec<(String, circuit_rust_proto::ledare::Mosfet)>)],
        ) -> Result<Vec<::fingers::Found>, Vec<String>> {
            let flat: Vec<::fingers::Flat<'_>> = (flat.iter())
                .map(|s| ::fingers::Flat {
                    path: &s.path,
                    layer: &s.layer,
                    rect: s.rect,
                    net: &s.net,
                    scope: &s.scope,
                })
                .collect();
            let walk: Vec<::fingers::Placed<'_>> = (walk.iter())
                .map(|w| ::fingers::Placed {
                    path: &w.path,
                    name: &w.name,
                    external: w.external,
                    dummies: w.dummies.clone(),
                })
                .collect();
            ::fingers::recognised(&flat, &walk, modules)
        }

        /// A finger as fingers.py's `Finger`, its wells its `Edge`s.
        pub(super) fn finger_value<'py>(
            py: Python<'py>,
            found: ::fingers::Found,
        ) -> PyResult<Bound<'py, PyAny>> {
            let finger = class_of(py, "ledare.layout.fingers", "Finger")?;
            let edge = class_of(py, "ledare.layout.fingers", "Edge")?;
            let wells = (found.wells.iter())
                .map(|e| edge.call1((e.x0, e.y0, e.x1, e.y1)))
                .collect::<PyResult<Vec<_>>>()?;
            let fields = PyDict::new(py);
            fields.set_item("path", found.path)?;
            fields.set_item("module", found.module)?;
            fields.set_item("device", found.device)?;
            fields.set_item("channel", Py::new(py, PyRect::value(py, found.channel)?)?)?;
            fields.set_item("direction", direction_word(found.direction))?;
            fields.set_item("source", found.source.map(side_name))?;
            fields.set_item(
                "diffusion",
                Py::new(py, PyRect::value(py, found.diffusion)?)?,
            )?;
            fields.set_item("source_diffusion", found.source_diffusion)?;
            fields.set_item("drain_diffusion", found.drain_diffusion)?;
            fields.set_item("well", within_word(found.well))?;
            fields.set_item("region", found.region)?;
            fields.set_item("wells", PyTuple::new(py, wells)?)?;
            fields.set_item("dummy", found.dummy)?;
            finger.call((), Some(&fields))
        }
    }

    /// The outline of the union of `rects`, exactly a list or a tuple of
    /// `Rect`s, as fingers.py's `Edge`s (`fingers::edges`).
    #[pyfunction]
    fn finger_edges<'py>(rects: &Bound<'py, PyAny>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let py = rects.py();
        if !rects.is_exact_instance_of::<PyList>() && !rects.is_exact_instance_of::<PyTuple>() {
            return Err(PyTypeError::new_err(format!(
                "rects must be a list or a tuple of Rects, not {}",
                type_name(rects)?
            )));
        }
        let read = (rects.try_iter()?)
            .map(|rect| {
                let rect = rect?;
                let Ok(rect) = rect.cast::<PyRect>() else {
                    return Err(PyTypeError::new_err(format!(
                        "rects must be Rects, not {}",
                        type_name(&rect)?
                    )));
                };
                Ok(rect.get().rect)
            })
            .collect::<PyResult<Vec<Rect>>>()?;
        let edge = class_of(py, "ledare.layout.fingers", "Edge")?;
        (::fingers::edges(&read).into_iter())
            .map(|e| edge.call1((e.x0, e.y0, e.x1, e.y1)))
            .collect()
    }

    /// Every MOSFET finger of `cell`, exactly a `Cell`, finished, and of the
    /// cells placed in it, flat, as fingers.py's `Finger`s
    /// (`fingers::recognised`): its shapes and cells read by `Cell.flat`
    /// and `Cell.walk`, Ledare's own code, as the Python read them, after
    /// `package`, exactly a circuit_pb2 `Package` as protobuf's serializer
    /// writes it; a FingerError, fingers.py's, listing every problem.
    #[pyfunction]
    fn fingers_of<'py>(
        cell: &Bound<'py, PyAny>,
        package: &Bound<'py, PyAny>,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let py = cell.py();
        let cell_class = class_of(py, "ledare.layout.cell", "Cell")?;
        if !cell.is_exact_instance(&cell_class) {
            return Err(PyTypeError::new_err(format!(
                "cell must be a Cell, not {}",
                type_name(cell)?
            )));
        }
        let package: circuit_rust_proto::ledare::Package =
            message_argument(package, "ledare.circuit.circuit_pb2", "Package", "package")?;
        let modules = fingers_reading::modules(&package);
        let flat = fingers_reading::flat(cell)?;
        let walk = fingers_reading::walk(cell)?;
        match fingers_reading::recognised(&flat, &walk, &modules) {
            Ok(found) => (found.into_iter())
                .map(|f| fingers_reading::finger_value(py, f))
                .collect(),
            Err(problems) => {
                let error = class_of(py, "ledare.layout.fingers", "FingerError")?;
                let name = cell.getattr(intern!(py, "name"))?;
                Err(PyErr::from_value(error.call1((name, problems))?))
            }
        }
    }

    // The statements' check, of the crate `statements`, which
    // statements.py calls (`stated_problem`). A statement crosses as
    // statements.py's dataclass, of the kind that its class is an instance
    // of, in the order in which the Python's `stated_problem` asked
    // (`written`), and its fields' values as Python holds them
    // (`statements::Written`), which the crate reads through Python's own
    // operations where the Python's check read them (`Held`); a refusal's
    // text is the statement's own `__format__`'s. A statement of a kind that
    // types is read as its typed record (`typed`).

    /// A value of Python's that the statements' checks read where the
    /// Python's check read it, through Python's own operations, each of
    /// which raises as itself (`statements::Object`). A str's contents,
    /// whether it is a tuple and an int's sign are read as it crosses, as
    /// Python reads them of its type alone.
    #[derive(Debug)]
    struct Held {
        object: Py<PyAny>,
        text: Option<String>,
        tuple: bool,
        wide: Option<bool>,
    }

    /// `read`, Python attached, what it raises kept for the crate to give
    /// back (`statements::Failure::Raised`).
    fn kept<T>(read: impl FnOnce(Python<'_>) -> PyResult<T>) -> Result<T, statements::Failure> {
        Python::attach(read).map_err(|e| statements::Failure::Raised(Box::new(e)))
    }

    impl statements::Object for Held {
        fn repr(&self) -> Result<String, statements::Failure> {
            kept(|py| Ok(self.object.bind(py).repr()?.to_str()?.to_string()))
        }

        fn text(&self) -> Result<String, statements::Failure> {
            kept(|py| Ok(formatted(self.object.bind(py))?.to_str()?.to_string()))
        }

        fn truthy(&self) -> Result<bool, statements::Failure> {
            kept(|py| self.object.bind(py).is_truthy())
        }

        fn items(&self) -> Result<statements::Items<'_>, statements::Failure> {
            let items = kept(|py| Ok(self.object.bind(py).try_iter()?.unbind()))?;
            Ok(Box::new(std::iter::from_fn(move || {
                let next = Python::attach(|py| {
                    Some(items.bind(py).clone().next()?.and_then(|i| given(&i)))
                });
                next.map(|item| item.map_err(|e| statements::Failure::Raised(Box::new(e))))
            })))
        }

        fn length(&self) -> Result<usize, statements::Failure> {
            kept(|py| self.object.bind(py).len())
        }

        fn blank(&self, form: statements::Blank) -> Result<bool, statements::Failure> {
            kept(|py| {
                let value = self.object.bind(py);
                Ok(match form {
                    statements::Blank::Spaces => {
                        !value.is_truthy()?
                            || value.call_method0(intern!(py, "isspace"))?.is_truthy()?
                    }
                    statements::Blank::Stripped => {
                        !value.call_method0(intern!(py, "strip"))?.is_truthy()?
                    }
                })
            })
        }

        fn is_word(&self, word: &str) -> Result<bool, statements::Failure> {
            kept(|py| {
                pyo3::types::PyString::new(py, word)
                    .as_any()
                    .eq(self.object.bind(py))
            })
        }

        fn equals(
            &self,
            other: &statements::Value,
            reflected: bool,
        ) -> Result<bool, statements::Failure> {
            kept(|py| {
                let (this, that) = (self.object.bind(py), python_of(py, other)?);
                if reflected {
                    that.eq(this)
                } else {
                    this.eq(that)
                }
            })
        }

        fn distinct(&self) -> Result<usize, statements::Failure> {
            kept(|py| {
                let set = py.get_type::<pyo3::types::PySet>();
                set.call1((self.object.bind(py),))?.len()
            })
        }

        fn common(
            &self,
            first: &statements::Value,
            second: &statements::Value,
        ) -> Result<Vec<statements::Value>, statements::Failure> {
            kept(|py| {
                let set = py.get_type::<pyo3::types::PySet>();
                let first = set.call1((python_of(py, first)?,))?;
                let second = set.call1((python_of(py, second)?,))?;
                sorted(&first.bitand(second)?)
            })
        }

        fn twice(&self, listed: bool) -> Result<Vec<statements::Value>, statements::Failure> {
            kept(|py| {
                let value = self.object.bind(py);
                let again = pyo3::types::PySet::empty(py)?;
                for item in value.try_iter()? {
                    let item = item?;
                    let within = if listed {
                        py.get_type::<PyList>().call1((value,))?
                    } else {
                        value.clone()
                    };
                    if within.call_method1(intern!(py, "count"), (&item,))?.gt(1)? {
                        again.add(if listed { item.str()?.into_any() } else { item })?;
                    }
                }
                sorted(&again)
            })
        }

        fn type_name(&self) -> Result<String, statements::Failure> {
            kept(|py| {
                Ok(self
                    .object
                    .bind(py)
                    .get_type()
                    .name()?
                    .to_str()?
                    .to_string())
            })
        }

        fn str(&self) -> Option<&str> {
            self.text.as_deref()
        }

        fn is_tuple(&self) -> bool {
            self.tuple
        }

        fn wide(&self) -> Option<bool> {
            self.wide
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    /// A value as statements.py's checks read it: a bool apart from an
    /// int, as `type(value) is int` tells them apart, an int of int's own
    /// within 64 bits, a str of str's own that is UTF-8, and any other as
    /// Python holds it (`Held`).
    fn given(value: &Bound<'_, PyAny>) -> PyResult<statements::Value> {
        use pyo3::types::{PyBool, PyInt, PyString};
        use statements::Value;
        if let Ok(b) = value.cast::<PyBool>() {
            return Ok(Value::Bool(b.is_true()));
        }
        // An int of int's own, compared as ints compare, by no method of a
        // value's own.
        let mut wide = None;
        if value.is_exact_instance_of::<PyInt>() {
            let negative = value.lt(0)?;
            let within = if negative {
                value.ge(i64::MIN)?
            } else {
                value.le(i64::MAX)?
            };
            if within {
                return Ok(Value::Int(value.extract()?));
            }
            wide = Some(negative);
        }
        // A str's contents, where they are UTF-8: one that isn't is of no
        // type that the checks take (decisions/routing.md), told
        // by the error of encoding it, the binding's own, which no check of
        // the Python's made.
        let text = match value.cast::<PyString>() {
            Ok(text) => text.to_str().ok().map(str::to_string),
            Err(_) => None,
        };
        Ok(match text {
            // The exact str's own object kept with it, which a call of
            // Python's on it takes as itself.
            Some(text) if value.is_exact_instance_of::<PyString>() => {
                Value::Str(statements::Text {
                    text: text.clone(),
                    given: Some(std::rc::Rc::new(Held {
                        object: value.clone().unbind(),
                        text: Some(text),
                        tuple: false,
                        wide: None,
                    })),
                })
            }
            text => Value::Object(std::rc::Rc::new(Held {
                object: value.clone().unbind(),
                text,
                tuple: value.is_instance_of::<PyTuple>(),
                wide,
            })),
        })
    }

    /// A value that a check gives back to Python: Python's own object, an
    /// exact str's too, or one made of the crate's, a tuple and a list
    /// among them, as the rows' figures of `state_problem` compare a
    /// statement's layers with a tuple of the crate's.
    fn python_of<'py>(py: Python<'py>, value: &statements::Value) -> PyResult<Bound<'py, PyAny>> {
        use statements::Value;
        Ok(match value {
            Value::Str(text) => match text
                .given
                .as_ref()
                .and_then(|given| given.as_any().downcast_ref::<Held>())
            {
                Some(held) => held.object.bind(py).clone(),
                None => pyo3::types::PyString::new(py, text).into_any(),
            },
            Value::Int(n) => n.into_pyobject(py)?.into_any(),
            Value::Bool(b) => pyo3::types::PyBool::new(py, *b).to_owned().into_any(),
            Value::Object(o) => match o.as_any().downcast_ref::<Held>() {
                Some(held) => held.object.bind(py).clone(),
                None => return Err(PyValueError::new_err("a value of no Python's")),
            },
            // A tuple or a list of the crate's own, which only the crate
            // makes, of strs, or of tuples of strs (a typed record's gaps),
            // and never of a value of Python's: its depth is the crate's.
            Value::Tuple(items) => PyTuple::new(py, python_items(py, items)?)?.into_any(),
            Value::List(items) => PyList::new(py, python_items(py, items)?)?.into_any(),
        })
    }

    /// `items`, each as `python_of` gives it back.
    fn python_items<'py>(
        py: Python<'py>,
        items: &[statements::Value],
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        items.iter().map(|item| python_of(py, item)).collect()
    }

    /// Python's `sorted(values)`, each as the checks read it.
    fn sorted(values: &Bound<'_, PyAny>) -> PyResult<Vec<statements::Value>> {
        let py = values.py();
        let sorted = py
            .import(intern!(py, "builtins"))?
            .getattr(intern!(py, "sorted"))?;
        sorted
            .call1((values,))?
            .try_iter()?
            .map(|item| given(&item?))
            .collect()
    }

    /// `format(value, "")`, as an f-string writes it.
    fn formatted<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, pyo3::types::PyString>> {
        let py = value.py();
        let format = py
            .import(intern!(py, "builtins"))?
            .getattr(intern!(py, "format"))?;
        Ok(format.call1((value, ""))?.cast_into()?)
    }

    /// What a statement's check raises: Python's own exception, or a
    /// TypeError in Python's words.
    fn reraised(failure: statements::Failure) -> PyErr {
        match failure {
            statements::Failure::Type(words) => pyo3::exceptions::PyTypeError::new_err(words),
            statements::Failure::Value(words) => PyValueError::new_err(words),
            statements::Failure::Raised(error) => match error.downcast::<PyErr>() {
                Ok(error) => *error,
                Err(_) => PyRuntimeError::new_err("an exception of no Python's"),
            },
        }
    }

    /// statements.py's classes of statements, `Cleared` last, which it
    /// gives once as it is imported (`statement_classes`).
    static STATEMENT_CLASSES: pyo3::sync::PyOnceLock<Py<PyTuple>> = pyo3::sync::PyOnceLock::new();

    /// Keeps statements.py's `classes`, in the order in which the Python's
    /// `stated_problem` asked `isinstance`, by which the checks tell a
    /// statement's kind.
    #[pyfunction]
    fn statement_classes(classes: &Bound<'_, PyTuple>) {
        let _ = STATEMENT_CLASSES.set(classes.py(), classes.clone().unbind());
    }

    /// The kind of `statement`: the name of statements.py's first class in
    /// `STATEMENT_CLASSES`' order that it is an instance of; "" of any
    /// other value.
    fn kind_of(statement: &Bound<'_, PyAny>) -> PyResult<String> {
        let py = statement.py();
        let classes = STATEMENT_CLASSES
            .get(py)
            .ok_or_else(|| PyRuntimeError::new_err("statements.py gives its classes"))?;
        for class in classes.bind(py).iter() {
            if statement.is_instance(&class)? {
                return Ok(class.cast_into::<PyType>()?.name()?.to_str()?.to_string());
            }
        }
        Ok(String::new())
    }

    /// A statement of statements.py's as Python holds it, of its kind
    /// (`kind_of`), by its fields; any other value a `Cleared`, by its
    /// `rows`.
    fn written(statement: &Bound<'_, PyAny>) -> PyResult<statements::Written> {
        written_as(statement, &kind_of(statement)?)
    }

    /// `written`, of kind `class`.
    fn written_as(statement: &Bound<'_, PyAny>, class: &str) -> PyResult<statements::Written> {
        use statements::{Relaxed, Written};
        let field =
            |name: &str| -> PyResult<statements::Value> { given(&statement.getattr(name)?) };
        let relaxed = |kind: Relaxed| -> PyResult<Written> {
            Ok(Written::Relaxation {
                kind,
                nets: field("nets")?,
                layers: field("layers")?,
                why: field("why")?,
                // A NoEndPads's vias; no other kind names any.
                at: if kind == Relaxed::NoEndPads {
                    field("at")?
                } else {
                    statements::Value::Tuple(Vec::new())
                },
            })
        };
        Ok(match class {
            "Shielded" => Written::Shielded {
                net: field("net")?,
                by: field("by")?,
            },
            "Alike" => Written::Alike {
                gaps: field("gaps")?,
                why: field("why")?,
            },
            "Spaced" => Written::Spaced {
                a: field("a")?,
                b: field("b")?,
                times: field("times")?,
            },
            "Widened" => Written::Widened {
                nets: field("nets")?,
                nm: field("nm")?,
                layers: field("layers")?,
            },
            "SameMetal" => Written::SameMetal {
                members: field("members")?,
                coverage: field("coverage")?,
            },
            "SingleCuts" => Written::SingleCuts {
                nets: field("nets")?,
                why: field("why")?,
                at: field("at")?,
            },
            "LeastWidths" => relaxed(Relaxed::LeastWidths)?,
            "NoEndPads" => relaxed(Relaxed::NoEndPads)?,
            "NoNotchFill" => relaxed(Relaxed::NoNotchFill)?,
            "LeastEndCaps" => relaxed(Relaxed::LeastEndCaps)?,
            "LeastEnclosures" => relaxed(Relaxed::LeastEnclosures)?,
            "LeastSpaces" => relaxed(Relaxed::LeastSpaces)?,
            "NoMatchedEnclosures" => Written::NoMatchedEnclosures {
                devices: field("devices")?,
                why: field("why")?,
            },
            "AllowUnrelatedConductors" => Written::AllowUnrelatedConductors {
                members: field("members")?,
                why: field("why")?,
            },
            "Ordered" => Written::Ordered {
                first: field("first")?,
                second: field("second")?,
                relation: field("relation")?,
                layers: field("layers")?,
            },
            "TwoCuts" => Written::TwoCuts {
                at: field("at")?,
                along: field("along")?,
            },
            "CutChoices" => Written::CutChoices {
                mode: field("mode")?,
            },
            "Sided" => Written::Sided {
                via: field("via")?,
                other: field("other")?,
                relation: field("relation")?,
                layer: field("layer")?,
                shape: {
                    let shape = statement.getattr("shape")?;
                    if shape.is_none() {
                        None
                    } else {
                        Some(given(&shape)?)
                    }
                },
            },
            _ => Written::Cleared {
                rows: field("rows")?,
            },
        })
    }

    /// `refusal` of `statement`, after its text where the Python wrote
    /// `f"{statement}: {words}"`.
    fn refused<'py>(
        statement: &Bound<'py, PyAny>,
        refusal: statements::Refusal,
    ) -> PyResult<Bound<'py, PyAny>> {
        let words = pyo3::types::PyString::new(statement.py(), &refusal.words);
        if !refusal.of_text {
            return Ok(words.into_any());
        }
        formatted(statement)?.add(": ")?.add(words)
    }

    /// The typed record of `statement`, a ValueError of the check's words
    /// where it refuses it, as the checks that read typed records are given
    /// a statement that its own check passed.
    fn typed(statement: &Bound<'_, PyAny>) -> PyResult<statements::Stated> {
        match statements::checked(&written(statement)?).map_err(reraised)? {
            Ok(Some(record)) => Ok(record),
            Ok(None) => Err(PyValueError::new_err("a statement that no record holds")),
            Err(refusal) => Err(PyValueError::new_err(refused(statement, refusal)?.unbind())),
        }
    }

    /// statements.py's class of statements named `name`.
    fn class_named<'py>(py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let classes = STATEMENT_CLASSES
            .get(py)
            .ok_or_else(|| PyRuntimeError::new_err("statements.py gives its classes"))?;
        for class in classes.bind(py).iter() {
            if class.cast::<PyType>()?.name()?.to_str()? == name {
                return Ok(class);
            }
        }
        Err(PyRuntimeError::new_err(format!(
            "no statement's class {name}"
        )))
    }

    /// What is wrong with `statement`, a statement of statements.py's, as
    /// written; "" if nothing is (`statements::checked`).
    #[pyfunction]
    fn stated_problem<'py>(statement: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        match statements::checked(&written(statement)?).map_err(reraised)? {
            Ok(_) => Ok(pyo3::types::PyString::new(statement.py(), "").into_any()),
            Err(refusal) => refused(statement, refusal),
        }
    }

    fn same_metal(statement: &Bound<'_, PyAny>) -> PyResult<statements::SameMetal> {
        match typed(statement)? {
            statements::Stated::SameMetal(s) => Ok(s),
            _ => Err(PyValueError::new_err("not a same metal")),
        }
    }

    /// A schematic's module, from circuit_pb2's message.
    fn module_of(module: &Bound<'_, PyAny>) -> PyResult<circuit_rust_proto::ledare::Module> {
        let bytes: Vec<u8> = module
            .call_method0(intern!(module.py(), "SerializeToString"))?
            .extract()?;
        circuit_rust_proto::ledare::Module::decode_from_slice(&bytes)
            .map_err(|e| PyValueError::new_err(format!("the module doesn't decode: {e}")))
    }

    /// The place among `module`'s devices of each of its MOSFETs, by name,
    /// in their order, a name's last MOSFET kept at its first's place, as
    /// Python's dict keeps it (`statements::mosfets`).
    #[pyfunction]
    fn mosfets(module: &Bound<'_, PyAny>) -> PyResult<Vec<(String, usize)>> {
        let module = module_of(module)?;
        let found = statements::mosfets(&module);
        let devices = match &module.body {
            Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) => {
                &netlist.devices[..]
            }
            _ => &[],
        };
        Ok(found
            .into_iter()
            .map(|(name, _)| {
                let at = devices
                    .iter()
                    .rposition(|d| {
                        d.name == name
                            && matches!(
                                d.kind,
                                Some(circuit_rust_proto::ledare::device::Kind::Mosfet(_))
                            )
                    })
                    .expect("a MOSFET of the module");
                (name, at)
            })
            .collect())
    }

    /// The exception that Python raises where the shares' arithmetic
    /// fails, of its class, in its words (`statements::Arithmetic`).
    fn arithmetic(failure: statements::Arithmetic) -> PyErr {
        let words = failure.to_string();
        match failure {
            statements::Arithmetic::ZeroDivision => PyZeroDivisionError::new_err(words),
            statements::Arithmetic::Overflow(_) => PyOverflowError::new_err(words),
            statements::Arithmetic::Empty => PyValueError::new_err(words),
        }
    }

    /// The same metal's tolerance, in parts of 10,000
    /// (`statements::EQUAL_METAL_PARTS`), and as a fraction
    /// (`statements::EQUAL_METAL`).
    #[pyfunction]
    fn equal_metal() -> (i64, f64) {
        (statements::EQUAL_METAL_PARTS, statements::EQUAL_METAL)
    }

    /// The Rust copies of Python's value types' methods, each with the
    /// Python that it copies, for the test that holds each to it
    /// (mirrored_test.py; decisions/layout_library.md, "A value type's
    /// data may be in both languages, ..."), through `_testing_copies` and
    /// `_testing_call`, apart from the extension's API, which no layout
    /// calls.
    mod testing {
        use pyo3::IntoPyObjectExt;
        use pyo3::exceptions::PyValueError;
        use pyo3::prelude::*;
        use pyo3::types::PyTuple;

        /// A `Rect`, read as the extension reads one.
        struct R(geometry::Rect);

        impl<'py> FromPyObject<'_, 'py> for R {
            type Error = PyErr;

            fn extract(rect: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(R(super::rect(&rect)?))
            }
        }

        /// spacing.py's `Obstacle`, as the spacing reads it: its
        /// rectangle, space, whether it joins and whether it is a plate's
        /// projection; its layer the extension doesn't read.
        struct O(spacing::Obstacle<'static>);

        impl<'py> FromPyObject<'_, 'py> for O {
            type Error = PyErr;

            fn extract(obstacle: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                let shape = obstacle.getattr("shape")?;
                Ok(O(spacing::Obstacle {
                    of: 0,
                    layer: "",
                    rect: super::rect(&shape.getattr("rect")?)?,
                    space: obstacle.getattr("space")?.extract()?,
                    joins: obstacle.getattr("joins")?.extract()?,
                    plate: obstacle.getattr("plate")?.extract()?,
                }))
            }
        }

        /// A `Shape`, as the joined pieces read one.
        struct S(::joined::Shape);

        impl<'py> FromPyObject<'_, 'py> for S {
            type Error = PyErr;

            fn extract(shape: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(S(super::joined_shape(&shape)?))
            }
        }

        /// facing.py's `Facing`, as the frames' facing reads it: its two
        /// rectangles and its space; its edges and its plate it doesn't
        /// read.
        struct F(placed::facing::Facing);

        impl<'py> FromPyObject<'_, 'py> for F {
            type Error = PyErr;

            fn extract(facing: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                let none = || (String::new(), 0);
                Ok(F(placed::facing::Facing {
                    left: super::rect(&facing.getattr("left")?)?,
                    right: super::rect(&facing.getattr("right")?)?,
                    space: facing.getattr("space")?.extract()?,
                    left_edges: (none(), none()),
                    right_edges: (none(), none()),
                    plate: "",
                }))
            }
        }

        /// A gap as placed.py gives it: `AtLeast`, by its nm, or an int,
        /// pinned.
        struct Gp(placed::Gap);

        impl<'py> FromPyObject<'_, 'py> for Gp {
            type Error = PyErr;

            fn extract(gap: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                if let Ok(nm) = gap.extract::<i64>() {
                    return Ok(Gp(placed::Gap::Pinned(nm)));
                }
                Ok(Gp(placed::Gap::AtLeast(gap.getattr("nm")?.extract()?)))
            }
        }

        /// A row's `Group`, read as the devices' drawing reads one.
        struct G(devices::mos::Group);

        impl<'py> FromPyObject<'_, 'py> for G {
            type Error = PyErr;

            fn extract(group: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(G(super::group_of(&group)?))
            }
        }

        /// connectivity.py's `Cornered`, its square computed from its two
        /// points, as the crate computes it.
        struct C(::cornered::Cornered);

        impl<'py> FromPyObject<'_, 'py> for C {
            type Error = PyErr;

            fn extract(meeting: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                let (kind, distance, first, second): (String, f64, (i64, i64), (i64, i64)) =
                    meeting.extract()?;
                let kind = match kind.as_str() {
                    "space" => ::cornered::Kind::Space,
                    "width" => ::cornered::Kind::Width,
                    _ => return Err(PyValueError::new_err(format!("no kind {kind:?}"))),
                };
                let along = |a: i64, b: i64| (i128::from(a) - i128::from(b)).unsigned_abs();
                let (dx, dy) = (along(first.0, second.0), along(first.1, second.1));
                Ok(C(::cornered::Cornered {
                    kind,
                    squared: dx * dx + dy * dy,
                    distance,
                    first,
                    second,
                }))
            }
        }

        /// A statement of statements.py's as Python holds it.
        struct W(statements::Written);

        impl<'py> FromPyObject<'_, 'py> for W {
            type Error = PyErr;

            fn extract(statement: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(W(super::written(&statement)?))
            }
        }

        /// A statement of statements.py's that its check passes, typed.
        struct St(statements::Stated);

        impl<'py> FromPyObject<'_, 'py> for St {
            type Error = PyErr;

            fn extract(statement: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(St(super::typed(&statement)?))
            }
        }

        /// The words of what a statement's text raised, as its exception's
        /// `str`.
        fn said(failure: statements::Failure) -> String {
            Python::attach(|py| super::reraised(failure).value(py).to_string())
        }

        /// A typed statement's text, by its record's own `Display`.
        fn shown(statement: statements::Stated) -> String {
            use statements::Stated;
            match statement {
                Stated::Shielded(x) => x.to_string(),
                Stated::Cleared(x) => x.to_string(),
                Stated::Alike(x) => x.to_string(),
                Stated::Spaced(x) => x.to_string(),
                Stated::Widened(x) => x.to_string(),
                Stated::SameMetal(x) => x.to_string(),
                Stated::SingleCuts(x) => x.to_string(),
                Stated::Relaxation(x) => x.to_string(),
                Stated::NoMatchedEnclosures(x) => x.to_string(),
                Stated::AllowUnrelatedConductors(x) => x.to_string(),
                Stated::Ordered(x) => x.to_string(),
                Stated::TwoCuts(x) => x.to_string(),
                Stated::CutChoices(x) => x.to_string(),
                Stated::Sided(x) => x.to_string(),
            }
        }

        /// A value or the words of its error, as Python's answer or its
        /// exception's `str`.
        type Answer<T> = (Option<T>, Option<String>);

        fn answer<T, E: std::fmt::Display>(found: Result<T, E>) -> Answer<T> {
            match found {
                Ok(value) => (Some(value), None),
                Err(error) => (None, Some(error.to_string())),
            }
        }

        /// mos.py's `Dimensions`, read as the devices' drawing reads one.
        struct D(devices::mos::Dimensions);

        impl<'py> FromPyObject<'_, 'py> for D {
            type Error = PyErr;

            fn extract(dimensions: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(D(super::dimensions_of(&dimensions)?))
            }
        }

        mirrored::mirrored! {
            spacing::Obstacle::clears as "Obstacle.clears"
                => |o: O, r: R, space: i64| o.0.clears(&r.0, space);
            joined::Shape::key_order as "relaxed_rules._shape_key"
                => |a: S, b: S| a.0.key_order(&b.0) as i8;
            devices::mos::Group::region as "Group.regions"
                => |g: G, i: i64| answer(g.0.region(i).map(str::to_string));
            devices::mos::Group::first as "Group.regions[0]"
                => |g: G| answer(g.0.first().map(str::to_string));
            devices::mos::Group::last as "Group.regions[-1]"
                => |g: G| answer(g.0.last().map(str::to_string));
            rows::placed::Gap::at_least as "AtLeast(nm)"
                => |nm: i64| answer(placed::Gap::at_least(nm).map(|g| g.to_string()));
            rows::placed::Gap::Display::fmt as "repr(gap), AtLeast.__repr__"
                => |g: Gp| g.0.to_string();
            rows::facing::Facing::need as "Facing.need" => |f: F| f.0.need();
            devices::mos::Dimensions::strap_width as "Dimensions.strap_widths"
                => |d: D, layer: String| answer(d.0.strap_width(&layer));
            cornered::Cornered::PartialEq::eq as "Cornered.__eq__"
                => |a: C, b: C| a.0 == b.0;
            cornered::Cornered::Ord::cmp as "Cornered.__lt__"
                => |a: C, b: C| a.0.cmp(&b.0) as i8;
            cornered::Cornered::PartialOrd::partial_cmp as "Cornered.__le__"
                => |a: C, b: C| a.0.partial_cmp(&b.0).map(|o| o as i8);
            statements::Written::text as "Stated.__str__, of any values"
                => |s: W| answer(s.0.text().map_err(said));
            statements::Spaced::sorted as "statements.spaced"
                => |a: Vec<String>, b: Vec<String>, times: i64| {
                    let s = statements::Spaced::sorted(&a, &b, times);
                    (s.a, s.b, s.times)
                };
            statements::Widened::sorted as "statements.widened"
                => |nets: Vec<String>, nm: i64, layers: Vec<String>| {
                    let w = statements::Widened::sorted(&nets, nm, &layers);
                    (w.nets, w.nm, w.layers)
                };
            statements::Relaxation::covers as "LeastSpaces.covers"
                => |s: St, a: String, b: String, layer: String| match s.0 {
                    statements::Stated::Relaxation(r) => r.covers(&a, &b, &layer),
                    _ => false,
                };
            statements::Shielded::Display::fmt as "Shielded.__str__" => |s: St| shown(s.0);
            statements::Cleared::Display::fmt as "Cleared.__str__" => |s: St| shown(s.0);
            statements::Alike::Display::fmt as "Alike.__str__" => |s: St| shown(s.0);
            statements::Spaced::Display::fmt as "Spaced.__str__" => |s: St| shown(s.0);
            statements::Widened::Display::fmt as "Widened.__str__" => |s: St| shown(s.0);
            statements::SameMetal::Display::fmt as "SameMetal.__str__" => |s: St| shown(s.0);
            statements::SingleCuts::Display::fmt as "SingleCuts.__str__" => |s: St| shown(s.0);
            statements::TwoCuts::Display::fmt as "TwoCuts.__str__" => |s: St| shown(s.0);
            statements::CutChoices::Display::fmt as "CutChoices.__str__" => |s: St| shown(s.0);
            statements::Relaxation::Display::fmt as "LeastWidths.__str__, ..., LeastSpaces.__str__"
                => |s: St| shown(s.0);
            statements::NoMatchedEnclosures::Display::fmt as "NoMatchedEnclosures.__str__"
                => |s: St| shown(s.0);
            statements::Ordered::Display::fmt as "Ordered.__str__" => |s: St| shown(s.0);
            statements::Sided::Display::fmt as "Sided.__str__" => |s: St| shown(s.0);
            statements::AllowUnrelatedConductors::Display::fmt as "AllowUnrelatedConductors.__str__"
                => |s: St| shown(s.0);
        }
    }

    /// Each Rust copy of a value type's method: its path and the Python
    /// that it copies (`testing`). For mirrored_test.py alone.
    #[pyfunction]
    fn _testing_copies() -> Vec<(&'static str, &'static str)> {
        testing::copies()
    }

    /// The Rust copy at `path` on `args` (`testing`). For
    /// mirrored_test.py alone.
    #[pyfunction]
    #[pyo3(signature = (path, *args))]
    fn _testing_call<'py>(
        py: Python<'py>,
        path: &str,
        args: &Bound<'py, PyTuple>,
    ) -> PyResult<Bound<'py, PyAny>> {
        testing::call(py, path, args)
    }

    /// How far, at most, the furthest point's distance is below what the
    /// tap distance gives, in nm (`taps::TOLERANCE_NM`).
    #[pyfunction]
    fn tap_tolerance_nm() -> f64 {
        taps::TOLERANCE_NM
    }

    /// The `Rect`s that the tap distance reads of `shapes`, a cell's, flat
    /// (`taps::read`): its n-wells, the contacts on its taps and its n-type
    /// diffusion outside n-wells, each the shape's own `Rect`. A shape of a
    /// layer that it doesn't read is read no further than its layer.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn tap_drawing<'py>(
        shapes: &Bound<'py, PyAny>,
    ) -> PyResult<(
        Bound<'py, PyTuple>,
        Bound<'py, PyTuple>,
        Bound<'py, PyTuple>,
    )> {
        let py = shapes.py();
        let mut objects = Vec::new();
        let mut read = Vec::new();
        for shape in shapes.try_iter()? {
            let shape = shape?;
            let layer: PyBackedStr = shape.getattr(intern!(py, "layer"))?.extract()?;
            let Some(layer) = taps::Layer::of(&layer) else {
                continue;
            };
            let object = shape.getattr(intern!(py, "rect"))?;
            read.push((layer, rect(&object)?));
            objects.push(object);
        }
        let found = taps::read(&read);
        let picked = |indices: &[usize]| PyTuple::new(py, indices.iter().map(|&i| &objects[i]));
        Ok((
            picked(&found.wells)?,
            picked(&found.contacts)?,
            picked(&found.ncomp)?,
        ))
    }

    /// The tap distance of each diffusion of a drawing
    /// (`taps::Distances`), which keeps each region's paths and the
    /// diffusion's spaces to n-wells as it finds them.
    #[pyclass(frozen)]
    struct TapDistances {
        distances: taps::Distances,
    }

    /// A `taps::Furthest` as taps.py's `Furthest` takes it.
    fn furthest(found: taps::Furthest) -> (f64, f64, f64, f64) {
        (found.distance, found.x, found.y, found.tolerance)
    }

    #[pymethods]
    impl TapDistances {
        #[new]
        fn new(
            wells: &Bound<'_, PyAny>,
            contacts: &Bound<'_, PyAny>,
            ncomp: &Bound<'_, PyAny>,
        ) -> PyResult<Self> {
            Ok(TapDistances {
                distances: taps::Distances::new(taps::Drawing {
                    wells: rects(wells)?,
                    contacts: rects(contacts)?,
                    ncomp: rects(ncomp)?,
                }),
            })
        }

        /// The region that `rect`'s middle is in, by its first well's
        /// index, None for the substrate.
        fn region(&self, rect: &Bound<'_, PyAny>) -> PyResult<Option<usize>> {
            Ok(self.distances.region(&self::rect(rect)?))
        }

        /// The furthest point of `diffusion`: its distance, x, y and
        /// tolerance.
        fn furthest(&self, diffusion: &Bound<'_, PyAny>) -> PyResult<(f64, f64, f64, f64)> {
            Ok(self::furthest(self.distances.furthest(&rect(diffusion)?)))
        }

        /// `diffusion`'s space to an n-well within `within` nm, which
        /// raises `emptied`'s error where that grows it empty.
        fn well_space(&self, diffusion: &Bound<'_, PyAny>, within: i64) -> PyResult<f64> {
            self.distances
                .well_space(&rect(diffusion)?, within)
                .map_err(emptied)
        }
    }

    /// The error of a window that grew empty, Python's `Rect`'s, in its
    /// words.
    fn emptied(empty: geometry::Empty) -> PyErr {
        PyValueError::new_err(empty.to_string())
    }

    /// The greatest sum of a point of `diffusion`'s distances in `a` and in
    /// `b` (`taps::widest_sum`): its sum, x, y and tolerance;
    /// AssertionError where their wells differ.
    #[pyfunction]
    fn tap_widest_sum(
        a: &Bound<'_, TapDistances>,
        b: &Bound<'_, TapDistances>,
        diffusion: &Bound<'_, PyAny>,
    ) -> PyResult<(f64, f64, f64, f64)> {
        taps::widest_sum(&a.get().distances, &b.get().distances, &rect(diffusion)?)
            .map(furthest)
            .map_err(|other| PyAssertionError::new_err(other.to_string()))
    }

    // The GDS file of a layout's cells, of the crate `cell_gds`, which
    // gds.py calls with its `Tech`.

    /// The cells' `Library`, its bytes, as the GDS file that gds.py writes
    /// (`cell_gds::write`): `fractured`, whether a relaxed strips' union of
    /// more than 199 vertices is cut into pieces, and a cell drawn
    /// elsewhere with a polygon of more refused, as `write`'s file has
    /// them, or each whole, as `library` gives it. `library` must be
    /// exactly bytes, then `tech` a `Tech`, then `fractured` exactly a
    /// bool, read in that order, any other a TypeError that names its type;
    /// the rules' refusals are the `Tech`'s, gds.py's ValueErrors, and a
    /// coordinate past 32 bits an OverflowError.
    #[pyfunction]
    fn gds_file<'py>(
        py: Python<'py>,
        library: &Bound<'py, PyAny>,
        tech: &Bound<'py, PyAny>,
        fractured: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, pyo3::types::PyBytes>> {
        let library = cell_gds_reading::bytes(library, "library")?;
        let Ok(tech) = tech.cast::<Tech>() else {
            return Err(PyTypeError::new_err(format!(
                "tech must be a _core.Tech, not {}",
                type_name(tech)?
            )));
        };
        if !fractured.is_exact_instance_of::<PyBool>() {
            return Err(PyTypeError::new_err(format!(
                "fractured must be a bool, not {}",
                type_name(fractured)?
            )));
        }
        // gdstk's limit, the classic format's 200 points, its first repeated.
        let most = if fractured.is_truthy()? {
            ::cell_gds::FRACTURED
        } else {
            0
        };
        let library = ::cell_gds::read(&library)
            .map_err(|error| PyValueError::new_err(format!("the cells' Library: {error}")))?;
        let rules = cell_gds_reading::Layers {
            py,
            tech: tech.get(),
        };
        let written =
            ::cell_gds::write(&library, &rules, most).map_err(|refusal| match refusal {
                ::cell_gds::Refusal::Raised(error) => error,
                ::cell_gds::Refusal::Value(words) => PyValueError::new_err(words),
                ::cell_gds::Refusal::Overflow(words) => PyOverflowError::new_err(words),
            })?;
        Ok(pyo3::types::PyBytes::new(py, &written))
    }

    /// `gds_file`'s readers, its own.
    mod cell_gds_reading {
        use super::*;

        /// `value`'s bytes, which must be exactly bytes.
        pub(super) fn bytes(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<u8>> {
            if !value.is_exact_instance_of::<pyo3::types::PyBytes>() {
                return Err(PyTypeError::new_err(format!(
                    "{what} must be bytes, not {}",
                    type_name(value)?
                )));
            }
            Ok(value.cast::<pyo3::types::PyBytes>()?.as_bytes().to_vec())
        }

        /// The PDK's GDS layers, metals and grid, as `cell_gds` asks them,
        /// of the `Tech`'s rules (`cell_gds`'s `Rules` of a `tech::Tech`),
        /// refused in its words.
        pub(super) struct Layers<'py, 't> {
            pub(super) py: Python<'py>,
            pub(super) tech: &'t Tech,
        }

        impl ::cell_gds::Rules for Layers<'_, '_> {
            type Error = PyErr;

            fn name(&self) -> &str {
                ::cell_gds::Rules::name(&self.tech.tech)
            }

            fn layer(&self, name: &str) -> PyResult<::cell_gds::Layer> {
                self.tech
                    .check(self.py, ::cell_gds::Rules::layer(&self.tech.tech, name))
            }

            fn metal(&self, name: &str) -> Option<usize> {
                ::cell_gds::Rules::metal(&self.tech.tech, name)
            }

            fn snap_down(&self, value: i64) -> PyResult<i64> {
                self.tech.check(
                    self.py,
                    ::cell_gds::Rules::snap_down(&self.tech.tech, value),
                )
            }
        }
    }
}
