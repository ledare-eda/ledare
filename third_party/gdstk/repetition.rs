// SPDX-License-Identifier: BSL-1.0
// SPDX-FileCopyrightText: Copyright 2020 Lucas Heitzmann Gabrielli

//! `references`' choice of an AREF or each placement an SREF, by whether
//! the array's vectors lie along the placed cell's axes (`normalized`,
//! `along`, `ALONG`), is derived from gdstk 0.9.62's src/reference.cpp
//! (`Reference::to_gds`), Copyright 2020 Lucas Heitzmann Gabrielli; under
//! the Boost Software License 1.0, as third_party/licenses/README.md says.
//! `read_array` follows the AREF branch of `read_gds` in src/library.cpp.

/// A GDS array's lattice in its points' units.
pub struct Repetition {
    origin: (f64, f64),
    v1: (f64, f64),
    v2: (f64, f64),
    columns: f64,
    rows: f64,
}

impl Repetition {
    /// Recovers the lattice from the file's three points and positive counts.
    pub fn new(
        origin: (f64, f64),
        columns_end: (f64, f64),
        rows_end: (f64, f64),
        columns: i16,
        rows: i16,
    ) -> Self {
        let (columns, rows) = (f64::from(columns), f64::from(rows));
        let v1 = (
            (columns_end.0 - origin.0) / columns,
            (columns_end.1 - origin.1) / columns,
        );
        let v2 = (
            (rows_end.0 - origin.0) / rows,
            (rows_end.1 - origin.1) / rows,
        );
        Self {
            origin,
            v1,
            v2,
            columns,
            rows,
        }
    }

    /// Recovers an AREF as gdstk read it, including its rectangular case.
    pub fn read_array(
        origin: (f64, f64),
        columns_end: (f64, f64),
        rows_end: (f64, f64),
        columns: i16,
        rows: i16,
        angle: f64,
        reflected: bool,
    ) -> Self {
        let (columns_end, rows_end) =
            if angle == 0.0 && !reflected && columns_end.1 == 0.0 && rows_end.0 == 0.0 {
                ((columns_end.0, origin.1), (origin.0, rows_end.1))
            } else {
                (columns_end, rows_end)
            };
        Self::new(origin, columns_end, rows_end, columns, rows)
    }

    /// Whether the two vectors lie on the placed cell's axes at `turn` radians.
    pub fn lies_on_axes(&self, turn: f64) -> bool {
        let (sa, ca) = (turn.sin(), turn.cos());
        let (x, y) = ((ca, sa), (-sa, ca));
        let ((u1, length1), (u2, length2)) = (normalized(self.v1), normalized(self.v2));
        (along(u1, length1, x) && along(u2, length2, y))
            || (along(u1, length1, y) && along(u2, length2, x))
    }

    /// The three AREF points in file order.
    pub fn array_points(&self) -> [(f64, f64); 3] {
        let ((ox, oy), v1, v2) = (self.origin, self.v1, self.v2);
        [
            self.origin,
            (ox + self.columns * v1.0, oy + self.columns * v1.1),
            (ox + self.rows * v2.0, oy + self.rows * v2.1),
        ]
    }

    /// One SREF position when the array must be expanded.
    pub fn placement(&self, column: i16, row: i16) -> (f64, f64) {
        let (i, j) = (f64::from(column), f64::from(row));
        let ((ox, oy), v1, v2) = (self.origin, self.v1, self.v2);
        (ox + (i * v1.0 + j * v2.0), oy + (i * v1.1 + j * v2.1))
    }
}

/// How near ±1 the dot of an array's vector, normalized, and an axis must
/// be for the vector to lie along the axis, as gdstk judged it
/// (`GDSTK_REFERENCE_REPETITION_TOLERANCE`).
const ALONG: f64 = 1e-12;

/// `vector` normalized, as gdstk's `Vec2::normalize` made it, and its
/// length; a vector of no length as it is.
fn normalized(vector: (f64, f64)) -> ((f64, f64), f64) {
    let length = (vector.0 * vector.0 + vector.1 * vector.1).sqrt();
    if length > 0.0 {
        ((vector.0 / length, vector.1 / length), length)
    } else {
        (vector, length)
    }
}

/// Whether the vector of `length` whose direction is `unit` lies along the
/// axis `axis`, either way, as gdstk judged it: of no length, or its dot
/// with the axis within `ALONG` of ±1.
fn along(unit: (f64, f64), length: f64, axis: (f64, f64)) -> bool {
    length == 0.0 || ((unit.0 * axis.0 + unit.1 * axis.1).abs() - 1.0).abs() < ALONG
}

#[cfg(test)]
#[test]
fn a_vector_is_along_an_axis_as_gdstk_judged_it() {
    let x = (1.0, 0.0);
    let along_x = |vector: (f64, f64)| {
        let (unit, length) = normalized(vector);
        along(unit, length, x)
    };
    // Within 1e-12 of ±1 as floats near 1 fall, which isn't the exact
    // bound: 10 nm off over 7,070,640 nm is along, over 7,070,000 isn't.
    let um = |nm: f64| nm * (1e-9 / 1e-6) / 7.0;
    assert!(along_x((um(7_070_640.0), um(10.0))));
    assert!(!along_x((um(7_070_000.0), um(10.0))));
    // Either way along it, and a vector of no length along every axis.
    assert!(along_x((-30.0, 0.0)));
    assert!(along_x((0.0, 0.0)));
    assert!(!along_x((30.0, 30.0)));
    let diagonal = (0.5_f64.sqrt(), 0.5_f64.sqrt());
    let (unit, length) = normalized((30.0, 30.0));
    assert!(along(unit, length, diagonal));
}
