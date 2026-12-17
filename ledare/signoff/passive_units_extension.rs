// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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
    use buffa::Message;
    use circuit_rust_proto::ledare::Package;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyType;

    /// `bytes` decoded as `M`, `what`'s, whose repeated fields may hold as
    /// many elements as a block's circuit has.
    fn decoded<M: Message>(bytes: &[u8], what: &str) -> PyResult<M> {
        build_decode::decode(bytes)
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
    /// whose turn it records and the strips and plates that it records
    /// drawing, each with its device, and its shapes, flat.
    type PlacedCell = (
        String,
        String,
        bool,
        Vec<(Box4, String)>,
        Vec<(Box4, String)>,
        Vec<(String, Box4, String)>,
    );

    fn placed_cells(given: Vec<PlacedCell>) -> Vec<passive_units::Placed> {
        let moved = |units: Vec<(Box4, String)>| -> Vec<(geometry::Rect, String)> {
            units.into_iter().map(|(r, d)| (rect(r), d)).collect()
        };
        given
            .into_iter()
            .map(
                |(path, name, quarter, turned, passives, shapes)| passive_units::Placed {
                    path,
                    name,
                    quarter,
                    turned: moved(turned),
                    passives: moved(passives),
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
    type UnitRead = (
        String,
        String,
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

    fn unit_read(u: passive_units::Unit) -> UnitRead {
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
            u.path,
            u.module,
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
    /// `error`, of its cell and its problems.
    fn unit_error(error: &Bound<'_, PyType>, refused: passive_units::UnitError) -> PyErr {
        match error.call1((refused.cell, refused.problems)) {
            Ok(made) => PyErr::from_value(made),
            Err(failed) => failed,
        }
    }

    /// Every unit of the passives of the cell `cell`, of the cells
    /// `placed` in it, with its n-wells `wells`, of the circuit `package`, by
    /// the layout rules `rules`.
    #[pyfunction]
    fn units(
        cell: &str,
        placed: Vec<PlacedCell>,
        wells: Vec<Box4>,
        package: &[u8],
        rules: &[u8],
        error: Bound<'_, PyType>,
    ) -> PyResult<Vec<UnitRead>> {
        let package: Package = decoded(package, "a circuit")?;
        let read: Option<pdk_rust_proto::ledare::LayoutRules> = decoded(rules, "the layout rules")
            .ok()
            .filter(|m: &pdk_rust_proto::ledare::LayoutRules| m.encode_to_vec() == rules);
        let wells: Vec<geometry::Rect> = wells.into_iter().map(rect).collect();
        let found =
            passive_units::units_of(cell, &placed_cells(placed), &wells, &package, read.as_ref())
                .map_err(|refused| match refused {
                passive_units::Refused::Units(e) => unit_error(&error, e),
                passive_units::Refused::Rules => PyValueError::new_err(
                    "rules's bytes don't decode and encode back to themselves, as protobuf's \
                         serializer writes them",
                ),
            })?;
        Ok(found.into_iter().map(unit_read).collect())
    }
}
