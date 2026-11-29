// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Kept figures of `rows` rows, none kept yet.
struct Store {
    key: Vec<f64>,
    value: Vec<f64>,
    limit: Vec<f64>,
    by: Vec<i64>,
}

impl Store {
    fn new(rows: usize) -> Store {
        Store {
            key: vec![-1.0; rows],
            value: vec![0.0; rows],
            limit: vec![0.0; rows],
            by: vec![0; rows],
        }
    }

    fn kept(&mut self) -> Kept<'_> {
        Kept {
            key: &mut self.key,
            value: &mut self.value,
            limit: &mut self.limit,
            by: &mut self.by,
        }
    }
}

fn matrix(values: &[f64], columns: usize) -> Matrix<'_> {
    Matrix {
        values,
        rows: values.len().checked_div(columns).unwrap_or(0),
        columns,
    }
}

fn shaped(values: &[f64], rows: usize, columns: usize) -> Matrix<'_> {
    Matrix {
        values,
        rows,
        columns,
    }
}

/// Of a row's columns, the first within 1e-9 of the most is kept, and only
/// where it is more than what was kept beyond 1e-9; a later state as near
/// keeps the earlier one.
#[test]
fn the_first_within_rounding_of_the_most_is_kept() {
    let mut store = Store::new(2);
    let mut names = Names::new_ok(2);
    let value = [1.0, 1.0 + 5e-10, 0.5, 2.0];
    let limits = [2.0, 2.0];
    record(
        store.kept(),
        &mut names,
        matrix(&value, 2),
        matrix(&limits, 1),
        0,
    )
    .unwrap();
    assert_eq!(store.by, vec![0, 1]);
    assert_eq!(store.key, vec![0.5, 1.0]);
    let later = [1.0 + 2e-10, 3.0];
    record(
        store.kept(),
        &mut names,
        matrix(&later, 1),
        matrix(&limits, 1),
        2,
    )
    .unwrap();
    assert_eq!(store.by, vec![0, 2]);
}

/// A row with a NaN figure keeps its first column, as NumPy's `max` and
/// `argmax` gave it, where it is finite and more; a limit of 0 compares
/// values, and a NaN limit puts its figure at -inf.
#[test]
fn nan_and_limits_of_0_and_nan() {
    let mut store = Store::new(3);
    let mut names = Names::new_ok(3);
    let value = [0.5, f64::NAN, 4.0, 3.0, 9.0, 1.0];
    let limits = [1.0, 0.0, f64::NAN];
    record(
        store.kept(),
        &mut names,
        matrix(&value, 2),
        matrix(&limits, 1),
        0,
    )
    .unwrap();
    assert_eq!(store.key[0], 0.5);
    assert_eq!((store.key[1], store.by[1]), (4.0, 0));
    assert_eq!(store.key[2], -1.0);
}

/// The figures that name a row: the first of those tied with its most, of
/// its judged verdict; its first where it carries only rounding.
#[test]
fn a_row_is_named_by_a_tied_figure_of_its_verdict() {
    let mut store = Store::new(2);
    let mut names = Names::new_ok(2);
    let value = [2.0 * (1.0 - 5e-8), 2.0 * (1.0 + 5e-8), 3e-15, 9e-15];
    let limits = [2.0, 2.0];
    record(
        store.kept(),
        &mut names,
        matrix(&value, 2),
        matrix(&limits, 1),
        0,
    )
    .unwrap();
    let zero = names.zero();
    assert_eq!(names.named(0, zero, true).map(|n| n.by), Some(1));
    assert_eq!(names.named(0, zero, false).map(|n| n.by), Some(0));
    assert_eq!(names.named(1, zero, false).map(|n| n.by), Some(0));
    assert_eq!(names.named(1, zero, true), None);
}

/// What NumPy refused, refused: figures of no column, and limits whose
/// columns don't repeat across them.
#[test]
fn what_numpy_refused() {
    let mut store = Store::new(1);
    let mut names = Names::new_ok(1);
    let none: [f64; 0] = [];
    assert!(
        record(
            store.kept(),
            &mut names,
            matrix(&none, 0),
            matrix(&[1.0], 1),
            0
        )
        .is_ok(),
        "no rows"
    );
    let value = [1.0, 2.0, 3.0];
    assert!(
        record(
            store.kept(),
            &mut names,
            matrix(&value, 3),
            matrix(&[1.0, 2.0], 2),
            0
        )
        .is_err()
    );
    assert!(
        names
            .add(
                &[1],
                matrix(&value, 3),
                matrix(&value, 3),
                matrix(&value, 3),
                0
            )
            .is_err()
    );
}

impl Names {
    fn new_ok(rows: usize) -> Names {
        Names::new(rows).expect("names")
    }
}

/// Rows of figures of no column are NumPy's ValueError, where rows of no
/// figure are nothing; limits of no column the Python's ZeroDivisionError.
#[test]
fn rows_of_no_column() {
    let mut store = Store::new(1);
    let mut names = Names::new_ok(1);
    assert_eq!(
        record(
            store.kept(),
            &mut names,
            shaped(&[], 1, 0),
            shaped(&[1.0], 1, 1),
            0
        ),
        Err(Raised::Value(
            "zero-size array to reduction operation maximum which has no identity".to_string()
        ))
    );
    assert_eq!(
        record(
            store.kept(),
            &mut names,
            shaped(&[], 0, 0),
            shaped(&[], 0, 1),
            0
        ),
        Ok(())
    );
    assert_eq!(
        record(
            store.kept(),
            &mut names,
            shaped(&[1.0], 1, 1),
            shaped(&[], 1, 0),
            0
        ),
        Err(Raised::ZeroDivision(
            "integer division or modulo by zero".to_string()
        ))
    );
    assert_eq!(store.key, vec![-1.0]);
}

/// A NaN figure names no row: its first finite figure does, and the
/// largest of the row's tied figures.
#[test]
fn a_nan_names_no_row() {
    let mut names = Names::new_ok(1);
    let current = [f64::NAN, 1.0];
    let value = [0.0, 1.0];
    let limit = [0.0, 0.0];
    names
        .add(
            &[0],
            matrix(&current, 2),
            matrix(&value, 2),
            matrix(&limit, 2),
            0,
        )
        .unwrap();
    let zero = names.zero();
    assert_eq!(
        names.named(0, zero, false).map(|n| (n.key, n.by)),
        Some((1.0, 1))
    );
    assert_eq!(
        names.named(0, 2.0, false).map(|n| (n.key, n.by)),
        Some((1.0, 1))
    );
}

/// Of five records each the most yet and none tied, the last names the
/// row, the band grown past its first allocation's.
#[test]
fn the_latest_of_many_names_its_row() {
    let mut store = Store::new(1);
    let mut names = Names::new_ok(1);
    let value = [1.0, 2.0, 3.0, 4.0, 5.0];
    record(
        store.kept(),
        &mut names,
        matrix(&value, 5),
        matrix(&[0.0], 1),
        0,
    )
    .unwrap();
    assert_eq!(store.by, vec![4]);
    let zero = names.zero();
    assert_eq!(names.named(0, zero, false).map(|n| n.by), Some(4));
}

/// Rows given twice are refused, as their figures would be added in one
/// batch where the Python's arrays took the last.
#[test]
fn rows_given_twice_are_refused() {
    let mut names = Names::new_ok(1);
    let figures = [2.0, 1.0];
    assert!(matches!(
        names.add(
            &[0, 0],
            matrix(&figures, 1),
            matrix(&figures, 1),
            matrix(&[0.0, 0.0], 1),
            0
        ),
        Err(Raised::Value(_))
    ));
}

/// The floor keeps a NaN's payload, as NumPy's `max` and its product kept
/// it.
#[test]
fn the_floor_keeps_a_nan_s_payload() {
    let payload = f64::from_bits(0x7ff8000000000042);
    let mut names = Names::new_ok(1);
    names
        .add(
            &[0],
            matrix(&[2.0], 1),
            matrix(&[payload], 1),
            matrix(&[0.0], 1),
            0,
        )
        .unwrap();
    assert_eq!(names.zero().to_bits(), 0x7ff8000000000042);
}

/// Names past NumPy's bound on an array's bytes are its ValueError, and
/// those within it too many to hold its MemoryError, in its words, before
/// anything is made.
#[test]
fn names_too_many_to_hold() {
    assert_eq!(
        Names::new(1 << 62).err(),
        Some(Raised::Value(
            "array is too big; `arr.size * arr.dtype.itemsize` is larger than the maximum \
             possible size."
                .to_string()
        ))
    );
    assert_eq!(
        Names::new((1 << 60) - 1).err(),
        Some(Raised::Memory(
            "Unable to allocate 8.00 EiB for an array with shape (1152921504606846975,) and \
             data type float64"
                .to_string()
        ))
    );
    assert_eq!(size_to_string(0), "0 bytes");
    assert_eq!(size_to_string(1024), "1.00 KiB");
    assert_eq!(size_to_string(256 << 20), "256. MiB");
    assert_eq!(size_to_string(1023 << 10), "1023. KiB");
    assert_eq!(size_to_string(1_048_166), "1.00 MiB");
}

/// Columns past what an int64 names from the first are refused before
/// anything is kept or named.
#[test]
fn columns_past_an_int64() {
    let mut store = Store::new(1);
    let mut names = Names::new_ok(1);
    let figures = [f64::NAN, 1.0];
    assert!(matches!(
        names.add(
            &[0],
            matrix(&figures, 2),
            matrix(&figures, 2),
            matrix(&[0.0, 0.0], 2),
            i64::MAX
        ),
        Err(Raised::Value(_))
    ));
    assert!(matches!(
        record(
            store.kept(),
            &mut names,
            matrix(&figures, 2),
            matrix(&[0.0], 1),
            i64::MAX
        ),
        Err(Raised::Value(_))
    ));
    assert_eq!(store.key, vec![-1.0]);
    assert_eq!(names.named(0, 0.0, false), None);
}

/// On a net whose largest figure is 10^6, the floor of its rounding is 0.1
/// (`NOISE`): 0.01 and 0.9, real currents 90 times apart, aren't tied, and
/// the larger names its row, as 0.5 after nought does; 0.01 and 0.09, both
/// within the floor, are, and the first names it (worst_test.py's, before
/// 4a moved it here).
#[test]
fn a_figure_above_the_floor_of_rounding_ties_with_none_within_it() {
    let rows = [[1e6, 1e6], [0.01, 0.9], [0.0, 0.5], [0.01, 0.09]];
    let values: Vec<f64> = rows.iter().flatten().copied().collect();
    let limits = vec![0.0; values.len()];
    let mut names = Names::new(rows.len()).expect("names");
    names
        .add(
            &[0, 1, 2, 3],
            shaped(&values, rows.len(), 2),
            shaped(&values, rows.len(), 2),
            shaped(&limits, rows.len(), 2),
            0,
        )
        .expect("added");
    let zero = names.zero();
    assert!((zero - 0.1).abs() < 1e-16, "{zero}");
    let named: Vec<Option<i64>> = (0..rows.len())
        .map(|row| names.named(row, zero, false).map(|n| n.by))
        .collect();
    assert_eq!(named, [Some(0), Some(1), Some(1), Some(0)]);
}
