//! `ledare.signoff._passive_units`: the units of a cell's passives, of the
//! crate `passive_units`, which passive_units.py gives, an extension of its
//! own, as the sign-off checks' program and the matching test's both read
//! them, and neither loads the other's crates (proposals/layout_in_rust.md,
//! step 15c; Decided 15). A cell crosses as what passive_units.py's
//! `placed` reads of it, its rectangles (x0, y0, x1, y1), the circuit and
//! the layout rules as their bytes, the rules' as protobuf wrote them, which
//! must decode and encode back to themselves where a placed cell's passives
//! are first read, as the Python's `passive_shapes` held them; a unit
//! crosses back as the fields of its `Unit`, and the error as
//! passive_units.py's `UnitError`, which it passes.

#[pyo3::pymodule]
mod _passive_units {
    use buffa::{DecodeOptions, Message};
    use circuit_rust_proto::ledare::Package;
    use pyo3::exceptions::PyValueError;
    use pyo3::intern;
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyType};

    /// `bytes` decoded as `M`, `what`'s, whose repeated fields may hold as
    /// many elements as a block's circuit has.
    fn decoded<M: Message>(bytes: &[u8], what: &str) -> PyResult<M> {
        let options = DecodeOptions::new().with_element_memory_limit(usize::MAX);
        options
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("{what} doesn't decode: {e}")))
    }

    /// A rectangle as the Python gives it, (x0, y0, x1, y1).
    type Box4 = (i64, i64, i64, i64);

    fn rect((x0, y0, x1, y1): Box4) -> geometry::Rect {
        geometry::Rect { x0, y0, x1, y1 }
    }

    fn unrect(r: &geometry::Rect) -> Box4 {
        (r.x0, r.y0, r.x1, r.y1)
    }

    /// A cell placed in the top cell as passive_units.py gives it: its
    /// path, its name, whether its placement turns it a quarter, the plates
    /// whose turn it records with their devices, and its shapes, flat.
    type PlacedCell = (
        Vec<u8>,
        Vec<u8>,
        bool,
        Vec<(Box4, Vec<u8>)>,
        Vec<(String, Box4, String)>,
    );

    fn placed_cells(given: Vec<PlacedCell>) -> Vec<passive_units::Placed> {
        given
            .into_iter()
            .map(
                |(path, name, quarter, recorded, shapes)| passive_units::Placed {
                    path,
                    name,
                    quarter,
                    recorded: recorded.into_iter().map(|(r, d)| (rect(r), d)).collect(),
                    shapes: shapes
                        .into_iter()
                        .map(|(layer, r, net)| passive_units::Shape {
                            layer,
                            rect: rect(r),
                            net,
                        })
                        .collect(),
                },
            )
            .collect()
    }

    /// A unit as passive_units.py makes its `Unit` of it: its path,
    /// module, device, kind and body; its strip's direction, terminal a's
    /// side, cuts and head layer; how it lies against the n-wells, and in
    /// which; what lies over it; and whether it is a dummy.
    type UnitRead<'py> = (
        Bound<'py, PyBytes>,
        Bound<'py, PyBytes>,
        String,
        &'static str,
        Box4,
        (
            Option<&'static str>,
            Option<&'static str>,
            Vec<usize>,
            String,
        ),
        (&'static str, Option<usize>),
        Option<Vec<String>>,
        bool,
    );

    fn unit_read(py: Python<'_>, u: passive_units::Unit) -> UnitRead<'_> {
        let direction = u.direction.map(|d| match d {
            ::passive_shapes::Direction::X => "x",
            ::passive_shapes::Direction::Y => "y",
        });
        let kind = match u.kind {
            passive_units::Kind::Resistor => "resistor",
            passive_units::Kind::Capacitor => "capacitor",
        };
        let well = match u.well {
            geometry::Within::In => "in",
            geometry::Within::Out => "out",
            geometry::Within::Across => "across",
        };
        (
            PyBytes::new(py, &u.path),
            PyBytes::new(py, &u.module),
            u.device,
            kind,
            unrect(&u.body),
            (direction, u.a_side, u.contacts, u.head),
            (well, u.region),
            u.over,
            u.dummy,
        )
    }

    /// passive_units.py's `UnitError` of `refused`, made by its class,
    /// `error`, of the cell, `cell`, and its problems, each text again of
    /// its "surrogatepass" bytes.
    fn unit_error(
        error: &Bound<'_, PyType>,
        cell: &Bound<'_, PyAny>,
        refused: passive_units::UnitError,
    ) -> PyErr {
        let py = error.py();
        let made = refused
            .problems
            .iter()
            .map(|p| {
                PyBytes::new(py, p).call_method1(intern!(py, "decode"), ("utf-8", "surrogatepass"))
            })
            .collect::<PyResult<Vec<_>>>()
            .and_then(|problems| error.call1((cell, problems)));
        match made {
            Ok(made) => PyErr::from_value(made),
            Err(failed) => failed,
        }
    }

    /// Every unit of the passives of the cell `cell`, of the cells
    /// `placed` in it, each name as Python's "surrogatepass" bytes, with
    /// its n-wells `wells`, of the circuit `package`, by the layout rules
    /// `rules`.
    #[pyfunction]
    fn units<'py>(
        py: Python<'py>,
        cell: Bound<'py, PyAny>,
        placed: Vec<PlacedCell>,
        wells: Vec<Box4>,
        package: &[u8],
        rules: &[u8],
        error: Bound<'py, PyType>,
    ) -> PyResult<Vec<UnitRead<'py>>> {
        let package: Package = decoded(package, "a circuit")?;
        let read: Option<pdk_rust_proto::ledare::LayoutRules> = decoded(rules, "the layout rules")
            .ok()
            .filter(|m: &pdk_rust_proto::ledare::LayoutRules| m.encode_to_vec() == rules);
        let wells: Vec<geometry::Rect> = wells.into_iter().map(rect).collect();
        // The cell's own name the error is made of, as the Python gave it.
        let found =
            passive_units::units_of("", &placed_cells(placed), &wells, &package, read.as_ref())
                .map_err(|refused| match refused {
                    passive_units::Refused::Units(e) => unit_error(&error, &cell, e),
                    passive_units::Refused::Rules => PyValueError::new_err(
                        "rules's bytes don't decode and encode back to themselves, as protobuf's \
                         serializer writes them",
                    ),
                })?;
        Ok(found.into_iter().map(|u| unit_read(py, u)).collect())
    }
}
