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

/// Helper running `BatchRecorder` with fixed `chunk_cols` columns per push
/// over row-major `values` (`rows × cols`) and comparing `Store` and `Names`
/// bit-for-bit against unchunked `record`.
#[allow(clippy::too_many_arguments)]
fn assert_batch_matches_record(
    rows: usize,
    cols: usize,
    values: &[f64],
    limits: &[f64],
    limit_rows: usize,
    limit_cols: usize,
    first: i64,
    chunk_cols: usize,
) -> (Store, Names) {
    let lim_mat = shaped(limits, limit_rows, limit_cols);
    let mut ref_store = Store::new(rows);
    let mut ref_names = Names::new_ok(rows);
    record(
        ref_store.kept(),
        &mut ref_names,
        shaped(values, rows, cols),
        lim_mat,
        first,
    )
    .expect("unchunked record");

    let mut batch_store = Store::new(rows);
    let mut batch_names = Names::new_ok(rows);
    let mut rec = BatchRecorder::new(rows, lim_mat, first).expect("batch recorder");
    let mut c0 = 0;
    while c0 < cols {
        let c1 = (c0 + chunk_cols).min(cols);
        let width = c1 - c0;
        let mut chunk = Vec::with_capacity(rows * width);
        for r in 0..rows {
            chunk.extend_from_slice(&values[r * cols + c0..r * cols + c1]);
        }
        rec.push(&mut batch_names, shaped(&chunk, rows, width))
            .expect("push chunk");
        c0 = c1;
    }
    rec.finish(batch_store.kept()).expect("finish batch");

    assert_eq!(
        batch_store
            .key
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        ref_store
            .key
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        "key mismatch (chunk={chunk_cols})"
    );
    assert_eq!(
        batch_store
            .value
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        ref_store
            .value
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        "value mismatch (chunk={chunk_cols})"
    );
    assert_eq!(
        batch_store
            .limit
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        ref_store
            .limit
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        "limit mismatch (chunk={chunk_cols})"
    );
    assert_eq!(
        batch_store.by, ref_store.by,
        "by mismatch (chunk={chunk_cols})"
    );
    assert_eq!(
        batch_names.zero().to_bits(),
        ref_names.zero().to_bits(),
        "zero mismatch (chunk={chunk_cols})"
    );
    let zero = ref_names.zero();
    for r in 0..rows {
        for over_flag in [false, true] {
            let got = batch_names.named(r, zero, over_flag);
            let want = ref_names.named(r, zero, over_flag);
            assert_eq!(got, want, "named mismatch row {r} over={over_flag}");
        }
    }
    (batch_store, batch_names)
}

#[test]
fn batch_recorder_matches_full_batch_on_rounding_band_negative_nan_and_limits() {
    // 1. Rounding band drift case: [1.0, 1.0 + 0.75e-9, 1.0 + 1.5e-9].
    // Full batch selects column 1 (whereas naive per-column `record` calls would
    // skip col 1 and jump to col 2).
    let band_vals = [1.0, 1.0 + 0.75e-9, 1.0 + 1.5e-9];
    for chunk in [1, 2, 3] {
        let (store, _) = assert_batch_matches_record(1, 3, &band_vals, &[1.0], 1, 1, 10, chunk);
        assert_eq!(store.by, vec![11], "chunk={chunk} must select column 1");
    }

    // 2. All-negative finite row [-2.0, -1.0], [+1.0, NaN], [NaN, +1.0],
    //    signed-zero / negative / NaN limits, and tiny negative subnormals.
    let rows_vals = [
        -2.0,
        -1.0, // all-negative finite (empty band -> col 0, skipped by measured > 0)
        1.0,
        f64::NAN, // +1.0 followed by NaN -> col 0 kept
        f64::NAN,
        1.0, // NaN followed by +1.0 -> col 0 (NaN) does not update kept
        2.0,
        3.0, // limit = +0.0 -> compare values directly
        2.0,
        3.0, // limit = -0.0 -> compare values directly (l == 0.0)
        2.0,
        3.0, // limit = -1.0 -> converted to -inf, fallback col 0
        2.0,
        3.0, // limit = NaN -> converted to -inf, fallback col 0
        -1e-320,
        -1e-321, // negative subnormals where (-1e-321)*grown == -1e-321
    ];
    let limits = [1.0, 1.0, 1.0, 0.0, -0.0, -1.0, f64::NAN, 1.0];
    for chunk in [1, 2] {
        let (store, _) = assert_batch_matches_record(8, 2, &rows_vals, &limits, 8, 1, 5, chunk);
        assert_eq!(store.key[0], -1.0);
        assert_eq!((store.key[1], store.by[1]), (1.0, 5));
        assert_eq!(store.key[2], -1.0);
        assert_eq!((store.key[3], store.by[3]), (3.0, 6));
        assert_eq!((store.key[4], store.by[4]), (3.0, 6));
        assert_eq!(store.key[5], -1.0);
        assert_eq!(store.key[6], -1.0);
        assert_eq!(store.key[7], -1.0);
    }

    // 3. Repeating multi-column limits across chunk boundaries.
    let vals = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let lims = [2.0, 10.0];
    for chunk in [1, 2, 3, 6] {
        assert_batch_matches_record(1, 6, &vals, &lims, 1, 2, 0, chunk);
    }

    // 4. Error handling: zero columns on finish, zero-row no-op.
    let mut empty_store = Store::new(1);
    let rec = BatchRecorder::new(1, shaped(&[1.0], 1, 1), 0).expect("new");
    assert_eq!(
        rec.finish(empty_store.kept()),
        Err(Raised::Value(
            "zero-size array to reduction operation maximum which has no identity".to_string()
        ))
    );
    let mut zero_store = Store::new(0);
    let mut zero_names = Names::new_ok(0);
    let mut zero_rec = BatchRecorder::new(0, shaped(&[], 0, 1), 0).expect("zero rows");
    zero_rec.push(&mut zero_names, shaped(&[], 0, 2)).unwrap();
    zero_rec.finish(zero_store.kept()).unwrap();
}

#[test]
fn record_range_tiles_rows_bit_for_bit_identically_to_record() {
    let rows = 7;
    let cols = 4;
    let values: Vec<f64> = (0..rows * cols)
        .map(|k| ((k * 17 + 3) % 23) as f64 * 0.125)
        .collect();
    let limits: Vec<f64> = (0..rows * cols)
        .map(|k| {
            if k % 4 == 1 {
                f64::NAN
            } else {
                1.0 + (k % 5) as f64 * 0.5
            }
        })
        .collect();

    let mut ref_store = Store::new(rows);
    let mut ref_names = Names::new_ok(rows);
    record(
        ref_store.kept(),
        &mut ref_names,
        shaped(&values, rows, cols),
        shaped(&limits, rows, cols),
        12,
    )
    .expect("ref record");

    let mut tiled_store = Store::new(rows);
    let mut tiled_names = Names::new_ok(rows);
    for (r0, r1) in [(0usize, 2usize), (2, 5), (5, 7)] {
        let len = r1 - r0;
        let kept = Kept {
            key: &mut tiled_store.key[r0..r1],
            value: &mut tiled_store.value[r0..r1],
            limit: &mut tiled_store.limit[r0..r1],
            by: &mut tiled_store.by[r0..r1],
        };
        record_range(
            kept,
            &mut tiled_names,
            r0,
            shaped(&values[r0 * cols..r1 * cols], len, cols),
            shaped(&limits[r0 * cols..r1 * cols], len, cols),
            12,
        )
        .expect("tiled record_range");
    }

    assert_eq!(tiled_store.key, ref_store.key);
    assert_eq!(tiled_store.value, ref_store.value);
    assert_eq!(tiled_store.limit, ref_store.limit);
    assert_eq!(tiled_store.by, ref_store.by);
    assert_eq!(tiled_names.zero().to_bits(), ref_names.zero().to_bits());
    let zero = ref_names.zero();
    for r in 0..rows {
        for over_flag in [false, true] {
            assert_eq!(
                tiled_names.named(r, zero, over_flag),
                ref_names.named(r, zero, over_flag),
                "row {r} over={over_flag}"
            );
        }
    }

    // Out-of-bounds row_start fails with IndexError.
    let mut one_store = Store::new(1);
    let err = record_range(
        one_store.kept(),
        &mut tiled_names,
        rows,
        shaped(&values[..cols], 1, cols),
        shaped(&limits[..cols], 1, cols),
        0,
    );
    assert!(matches!(err, Err(Raised::Index(_))), "{err:?}");
}

/// `record_row` and `Names::largest_of` match `record_range` bit-for-bit across
/// multiple periods, rounding/tie boundaries, unlimited (`0.0`), negative, and
/// `NaN` limits, `NaN`/`Inf` figures, and error checks.
#[test]
fn record_row_matches_record_range_bit_for_bit() {
    let rows = 6usize;
    let limits_mat: [[f64; 4]; 6] = [
        [1.0, 2.0, 0.5, 4.0],
        [0.0, 0.0, 0.0, 0.0],
        [f64::NAN, 1.0, -1.0, f64::NAN],
        [f64::NAN, f64::NAN, f64::NAN, f64::NAN],
        [1.0, 1.0, 1.0, 1.0],
        [2.0, f64::INFINITY, 0.0, 1.0],
    ];
    let periods: [[[f64; 4]; 6]; 3] = [
        [
            [0.0, 0.0, 0.0, 0.0],
            [1.0, 1.0 + 5e-10, 0.5, 0.25],
            [5.0, 0.8, 9.0, 3.0],
            [2.0, 3.0, 4.0, 5.0],
            [1.0 - 5e-8, 1.0 + 5e-8, 0.5, 0.25],
            [f64::NAN, 3.0, 2.0, 0.5],
        ],
        [
            [0.4, 1.2, 0.3, 0.8],
            [1.0 + 2e-7, 0.5, 0.2, 0.1],
            [1.0, 1.0 + 1e-7, 2.0, 0.0],
            [1.0, 1.0, 1.0, 1.0],
            [2.0, 1.0, 0.0, 0.0],
            [1.0, 10.0, 2.5, f64::INFINITY],
        ],
        [
            [0.4, 1.2 + 5e-10, 0.3, 5.0],
            [0.0, 0.0, 0.0, 0.0],
            [0.0, 1.0 + 5e-10, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
            [2.0 * (1.0 + 5e-7), 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
        ],
    ];

    let mut ref_store = Store::new(rows);
    let mut ref_names = Names::new_ok(rows);
    let mut row_store = Store::new(rows);
    let mut row_names = Names::new_ok(rows);
    let flat_limits: Vec<f64> = limits_mat.iter().flatten().copied().collect();

    for (p, vals) in periods.iter().enumerate() {
        let first = (p * 4) as i64;
        let flat_vals: Vec<f64> = vals.iter().flatten().copied().collect();
        record_range(
            ref_store.kept(),
            &mut ref_names,
            0,
            shaped(&flat_vals, rows, 4),
            shaped(&flat_limits, rows, 4),
            first,
        )
        .expect("ref record_range");
        for r in 0..rows {
            record_row(
                RowKept {
                    key: &mut row_store.key[r],
                    value: &mut row_store.value[r],
                    limit: &mut row_store.limit[r],
                    by: &mut row_store.by[r],
                },
                &mut row_names,
                r,
                &vals[r],
                &limits_mat[r],
                first,
            )
            .expect("record_row");
        }
    }

    for r in 0..rows {
        assert_eq!(
            row_store.key[r].to_bits(),
            ref_store.key[r].to_bits(),
            "row {r} key"
        );
        assert_eq!(
            row_store.value[r].to_bits(),
            ref_store.value[r].to_bits(),
            "row {r} value"
        );
        assert_eq!(
            row_store.limit[r].to_bits(),
            ref_store.limit[r].to_bits(),
            "row {r} limit"
        );
        assert_eq!(row_store.by[r], ref_store.by[r], "row {r} by");
        assert_eq!(
            row_names.largest_of(r).to_bits(),
            ref_names.largest_of(r).to_bits(),
            "row {r} largest"
        );
    }
    assert_eq!(row_names.zero().to_bits(), ref_names.zero().to_bits());
    let zero = ref_names.zero();
    for r in 0..rows {
        for over_flag in [false, true] {
            assert_eq!(
                row_names.named(r, zero, over_flag),
                ref_names.named(r, zero, over_flag),
                "row {r} over={over_flag}"
            );
        }
    }

    // Error bounds: negative first, int64 overflow, and out-of-bounds row.
    let mut k = -1.0;
    let mut v = 0.0;
    let mut l = 0.0;
    let mut b = 0;
    assert!(matches!(
        record_row(
            RowKept {
                key: &mut k,
                value: &mut v,
                limit: &mut l,
                by: &mut b
            },
            &mut row_names,
            0,
            &[1.0; 4],
            &[1.0; 4],
            -1,
        ),
        Err(Raised::Value(_))
    ));
    assert!(matches!(
        record_row(
            RowKept {
                key: &mut k,
                value: &mut v,
                limit: &mut l,
                by: &mut b
            },
            &mut row_names,
            0,
            &[1.0; 4],
            &[1.0; 4],
            i64::MAX - 2,
        ),
        Err(Raised::Value(_))
    ));
    assert!(matches!(
        record_row(
            RowKept {
                key: &mut k,
                value: &mut v,
                limit: &mut l,
                by: &mut b
            },
            &mut row_names,
            rows,
            &[1.0; 4],
            &[1.0; 4],
            0,
        ),
        Err(Raised::Index(_))
    ));
}
