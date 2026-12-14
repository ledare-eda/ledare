// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The worst of a net's currents, cross-section by cross-section and cut by
//! cut (worst.py's `record` and `Names`), as the Python kept them, bit for
//! bit (proposals/done/layout_in_rust.md, step 16g): of each row's figures, a
//! column for each state, condition, set of resistances, exit and figure,
//! the first within rounding of the most, kept where it is more than what
//! was kept beyond rounding (`record`), which the verdicts read; and apart,
//! the figures that may name the row once every figure is in (`Names`),
//! which the report names it by (decisions/signoff.md, "Of tied
//! places, the first is named, apart from what is judged").

use std::collections::VecDeque;

use crate::Raised;
use signoff_numpy::{max, maximum};

/// How much larger a current must be than another to be another's worst,
/// which the verdicts read, as a fraction (worst.py's `_ROUNDING`).
pub const ROUNDING: f64 = 1e-9;

/// Two figures nearer than this are tied, as a fraction of the larger
/// (ties.py's `TIES`).
pub const TIES: f64 = 1e-6;

/// A figure within this of nought, as a fraction of its net's largest
/// figure of its kind, is its net's rounding (ties.py's `NOISE`).
pub const NOISE: f64 = 1e-7;

/// A matrix of figures, `rows` of `columns`, row after row: its rows are
/// its own, as a matrix of no column has rows.
#[derive(Clone, Copy, Debug)]
pub struct Matrix<'a> {
    pub values: &'a [f64],
    pub rows: usize,
    pub columns: usize,
}

impl Matrix<'_> {
    fn at(&self, row: usize, column: usize) -> f64 {
        self.values[row * self.columns + column]
    }

    fn row(&self, row: usize) -> &[f64] {
        &self.values[row * self.columns..(row + 1) * self.columns]
    }

    /// Whether its values are its rows' and columns'.
    fn whole(&self) -> bool {
        self.rows.checked_mul(self.columns) == Some(self.values.len())
    }
}

use numpy_size::size_to_string;

/// What a row's name gives (worst.py's `Named`): its figure against its
/// limit (the key), its value, its limit and which of the worst's states,
/// conditions, sets of resistances, exits and figures put it there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Named {
    pub key: f64,
    pub value: f64,
    pub limit: f64,
    pub by: i64,
}

impl Named {
    /// Whether its figure is over its limit: a limit of 0 is of a layer
    /// that no source limits, never over (worst.py's `_over`).
    pub fn over(&self) -> bool {
        over(self.key, self.limit)
    }
}

/// Whether a figure against its limit, `key`, is over it.
pub fn over(key: f64, limit: f64) -> bool {
    limit > 0.0 && key > 1.0
}

/// What may name one row: its first figure, its most yet, the largest of
/// its values' sizes, and those that were the most yet when they came,
/// from `start` on those tied with the most.
#[derive(Clone, Debug)]
struct Row {
    first: Option<Named>,
    most: f64,
    largest: f64,
    band: Vec<Named>,
    start: usize,
}

/// For each row, a cross-section or a cut, the figures that may name it,
/// so that its name is chosen once every figure is in (worst.py's `Names`).
#[derive(Clone, Debug)]
pub struct Names {
    rows: Vec<Row>,
}

impl Names {
    /// Names of `rows` rows, none named yet. A MemoryError, in NumPy's
    /// words of the Python's first array of a float64 each, where they
    /// don't fit, before anything is made.
    pub fn new(rows: usize) -> Result<Names, Raised> {
        // NumPy's bound on an array's bytes, past which it refuses the
        // shape before it allocates anything.
        if rows as u128 * 8 > i64::MAX as u128 {
            return Err(Raised::Value(
                "array is too big; `arr.size * arr.dtype.itemsize` is larger than the \
                 maximum possible size."
                    .to_string(),
            ));
        }
        let mut found = Vec::new();
        if found.try_reserve_exact(rows).is_err() {
            return Err(Raised::Memory(format!(
                "Unable to allocate {} for an array with shape ({rows},) and data type float64",
                size_to_string(rows as u128 * 8)
            )));
        }
        found.resize(
            rows,
            Row {
                first: None,
                most: f64::NEG_INFINITY,
                largest: 0.0,
                band: Vec::new(),
                start: 0,
            },
        );
        Ok(Names { rows: found })
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The figures of `rows`, of `current` a row each (each against its
    /// limit, or the value, without one; -inf where it doesn't apply),
    /// `value` and `limit` alike, a column for each of the worst's from
    /// `first` on. A row past the names' is an IndexError, as NumPy's.
    pub fn add(
        &mut self,
        rows: &[usize],
        current: Matrix<'_>,
        value: Matrix<'_>,
        limit: Matrix<'_>,
        first: i64,
    ) -> Result<(), Raised> {
        let columns = current.columns;
        let shaped = |m: &Matrix<'_>| m.whole() && m.rows == rows.len() && m.columns == columns;
        if !(shaped(&current) && shaped(&value) && shaped(&limit)) {
            return Err(Raised::Value(
                "figures, values and limits of a row for each of the rows, alike".to_string(),
            ));
        }
        if columns > 0 && first.checked_add(columns as i64 - 1).is_none() {
            return Err(Raised::Value(
                "columns past what an int64 names".to_string(),
            ));
        }
        let mut sorted = rows.to_vec();
        sorted.sort_unstable();
        if sorted.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(Raised::Value("rows given more than once".to_string()));
        }
        if let Some(&row) = rows.iter().find(|&&row| row >= self.rows.len()) {
            return Err(Raised::Index(format!(
                "index {row} is out of bounds for axis 0 with size {}",
                self.rows.len()
            )));
        }
        self.add_rows(rows.iter().copied(), current, value, limit, first)
    }

    /// As [`Names::add`] over the contiguous row range
    /// `row_start..row_start + current.rows`, avoiding index-list and
    /// duplicate-check allocations.
    fn add_range(
        &mut self,
        row_start: usize,
        current: Matrix<'_>,
        value: Matrix<'_>,
        limit: Matrix<'_>,
        first: i64,
    ) -> Result<(), Raised> {
        let rows = current.rows;
        let columns = current.columns;
        let shaped = |m: &Matrix<'_>| m.whole() && m.rows == rows && m.columns == columns;
        if !(shaped(&current) && shaped(&value) && shaped(&limit)) {
            return Err(Raised::Value(
                "figures, values and limits of a row for each of the rows, alike".to_string(),
            ));
        }
        if columns > 0 && first.checked_add(columns as i64 - 1).is_none() {
            return Err(Raised::Value(
                "columns past what an int64 names".to_string(),
            ));
        }
        let Some(row_end) = row_start.checked_add(rows) else {
            return Err(Raised::Index(format!(
                "index {row_start} is out of bounds for axis 0 with size {}",
                self.rows.len()
            )));
        };
        if row_end > self.rows.len() {
            return Err(Raised::Index(format!(
                "index {} is out of bounds for axis 0 with size {}",
                row_start.max(self.rows.len()),
                self.rows.len()
            )));
        }
        self.add_rows(row_start..row_end, current, value, limit, first)
    }

    fn add_rows(
        &mut self,
        rows: impl Iterator<Item = usize>,
        current: Matrix<'_>,
        value: Matrix<'_>,
        limit: Matrix<'_>,
        first: i64,
    ) -> Result<(), Raised> {
        let columns = current.columns;
        let mut stack_sizes = [0.0f64; 8];
        let mut heap_sizes = Vec::new();
        if columns > stack_sizes.len() {
            heap_sizes.try_reserve_exact(columns).map_err(|_| {
                Raised::Memory(format!(
                    "Unable to allocate {} for an array with shape ({columns},) and data type \
                     float64",
                    size_to_string(columns as u128 * 8),
                ))
            })?;
        }
        for (i, row) in rows.enumerate() {
            let named = &mut self.rows[row];
            let finite = |c: usize| current.at(i, c).is_finite();
            if named.first.is_none()
                && let Some(c) = (0..columns).find(|&c| finite(c))
            {
                named.first = Some(Named {
                    key: current.at(i, c),
                    value: value.at(i, c),
                    limit: limit.at(i, c),
                    by: first + c as i64,
                });
            }
            // NumPy's `max` of the row's sizes and its `maximum` with the
            // largest yet, a NaN's payload kept as theirs.
            let sizes: &[f64] = if columns <= stack_sizes.len() {
                for (c, slot) in stack_sizes.iter_mut().enumerate().take(columns) {
                    *slot = if finite(c) { value.at(i, c).abs() } else { 0.0 };
                }
                &stack_sizes[..columns]
            } else {
                heap_sizes.clear();
                for c in 0..columns {
                    heap_sizes.push(if finite(c) { value.at(i, c).abs() } else { 0.0 });
                }
                &heap_sizes
            };
            if let Some(most) = max(sizes) {
                named.largest = maximum(named.largest, most);
            }
            // Each column's figure that is the most yet of the row.
            let mut running = named.most;
            for c in 0..columns {
                let figure = current.at(i, c);
                let breaks = finite(c) && figure > running;
                running = maximum(running, if finite(c) { figure } else { f64::NEG_INFINITY });
                if !breaks {
                    continue;
                }
                named.band.push(Named {
                    key: figure,
                    value: value.at(i, c),
                    limit: limit.at(i, c),
                    by: first + c as i64,
                });
                named.most = figure;
                // Those no longer tied with the most, from the first on.
                while named.start < named.band.len() - 1 {
                    let front = named.band[named.start].key;
                    let most = named.most;
                    if most - front > TIES * maximum(front.abs(), most.abs()) {
                        named.start += 1;
                    } else {
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    /// The figure that names `row`, of its judged verdict, `over` its
    /// limit or not: its first where every figure of it is within `zero`
    /// of nought; else the first of those tied with its most. None where no
    /// figure of it is finite, or where that figure's verdict isn't
    /// `over`'s.
    pub fn named(&self, row: usize, zero: f64, over: bool) -> Option<Named> {
        let named = &self.rows[row];
        let first = named.first?;
        if named.largest <= zero {
            return (first.over() == over).then_some(first);
        }
        named.band[named.start..]
            .iter()
            .find(|found| found.over() == over)
            .copied()
    }

    /// The largest finite applicable value size seen on `row` so far (`0.0`
    /// before any finite figure is recorded).
    pub(crate) fn largest_of(&self, row: usize) -> f64 {
        self.rows[row].largest
    }

    /// Zero-allocation single-row equivalent of [`Names::add_range`] for a
    /// fixed-width row of figures (`current`, `value`, `limit` all of the same
    /// length `<= 8`).
    fn add_row(
        &mut self,
        row: usize,
        current: &[f64],
        value: &[f64],
        limit: &[f64],
        first: i64,
    ) -> Result<(), Raised> {
        let columns = current.len();
        if value.len() != columns || limit.len() != columns {
            return Err(Raised::Value(
                "figures, values and limits of a row for each of the rows, alike".to_string(),
            ));
        }
        if columns > 0 && first.checked_add(columns as i64 - 1).is_none() {
            return Err(Raised::Value(
                "columns past what an int64 names".to_string(),
            ));
        }
        if row >= self.rows.len() {
            return Err(Raised::Index(format!(
                "index {row} is out of bounds for axis 0 with size {}",
                self.rows.len()
            )));
        }
        let named = &mut self.rows[row];
        if named.first.is_none()
            && let Some(c) = (0..columns).find(|&c| current[c].is_finite())
        {
            named.first = Some(Named {
                key: current[c],
                value: value[c],
                limit: limit[c],
                by: first + c as i64,
            });
        }
        let mut stack_sizes = [0.0f64; 8];
        let mut heap_sizes = Vec::new();
        let sizes: &[f64] = if columns <= stack_sizes.len() {
            for (c, slot) in stack_sizes.iter_mut().enumerate().take(columns) {
                *slot = if current[c].is_finite() {
                    value[c].abs()
                } else {
                    0.0
                };
            }
            &stack_sizes[..columns]
        } else {
            heap_sizes.try_reserve_exact(columns).map_err(|_| {
                Raised::Memory(format!(
                    "Unable to allocate {} for an array with shape ({columns},) and data type \
                     float64",
                    size_to_string(columns as u128 * 8),
                ))
            })?;
            for c in 0..columns {
                heap_sizes.push(if current[c].is_finite() {
                    value[c].abs()
                } else {
                    0.0
                });
            }
            &heap_sizes
        };
        if let Some(most) = max(sizes) {
            named.largest = maximum(named.largest, most);
        }
        let mut running = named.most;
        for c in 0..columns {
            let figure = current[c];
            let finite = figure.is_finite();
            let breaks = finite && figure > running;
            running = maximum(running, if finite { figure } else { f64::NEG_INFINITY });
            if !breaks {
                continue;
            }
            named.band.push(Named {
                key: figure,
                value: value[c],
                limit: limit[c],
                by: first + c as i64,
            });
            named.most = figure;
            while named.start < named.band.len() - 1 {
                let front = named.band[named.start].key;
                let most = named.most;
                if most - front > TIES * maximum(front.abs(), most.abs()) {
                    named.start += 1;
                } else {
                    break;
                }
            }
        }
        Ok(())
    }

    /// The floor of nought: the noise of the largest figure of the rows.
    pub fn zero(&self) -> f64 {
        if self.rows.is_empty() {
            return 0.0;
        }
        let largest: Vec<f64> = self.rows.iter().map(|row| row.largest).collect();
        NOISE * max(&largest).unwrap_or(0.0)
    }
}

/// What is kept of each row, a cross-section or a cut: its figure against
/// its limit (the key, -1 where none is kept), its value, its limit and
/// which put it there, a slice each, a row each (worst.py's `Worst`'s).
pub struct Kept<'a> {
    pub key: &'a mut [f64],
    pub value: &'a mut [f64],
    pub limit: &'a mut [f64],
    pub by: &'a mut [i64],
}

/// Converts raw figure `v` against limit `l` using `worst::record`'s exact
/// positive / signed-zero / negative-or-NaN rule.
#[inline]
fn converted(v: f64, l: f64) -> f64 {
    if l > 0.0 {
        v / l
    } else if l == 0.0 {
        v
    } else {
        f64::NEG_INFINITY
    }
}

/// Single-row mutable view into [`Kept`] for zero-allocation [`record_row`].
pub(crate) struct RowKept<'a> {
    pub key: &'a mut f64,
    pub value: &'a mut f64,
    pub limit: &'a mut f64,
    pub by: &'a mut i64,
}

/// Zero-allocation single-row equivalent of [`record_range`] for one row of
/// `N` figures against its `N` limits (`N > 0`, `N <= 8`).
pub(crate) fn record_row<const N: usize>(
    kept: RowKept<'_>,
    names: &mut Names,
    row: usize,
    values: &[f64; N],
    limits: &[f64; N],
    first: i64,
) -> Result<(), Raised> {
    const {
        assert!(N > 0 && N <= 8);
    }
    if first < 0 || first.checked_add(N as i64 - 1).is_none() {
        return Err(Raised::Value(
            "columns past what an int64 names".to_string(),
        ));
    }
    if row >= names.len() {
        return Err(Raised::Index(format!(
            "index {row} is out of bounds for axis 0 with size {}",
            names.len()
        )));
    }
    let mut current = [0.0f64; N];
    for c in 0..N {
        current[c] = converted(values[c], limits[c]);
    }
    let grown = 1.0 + ROUNDING;
    let most = max(&current).unwrap_or(f64::NEG_INFINITY);
    let column = (0..N).find(|&c| current[c] * grown >= most).unwrap_or(0);
    let (chosen, measured) = (current[column], values[column]);
    if chosen > *kept.key * grown && measured > 0.0 {
        *kept.key = chosen;
        *kept.value = measured;
        *kept.limit = limits[column];
        *kept.by = first + column as i64;
    }
    names.add_row(row, &current, values, limits, first)
}

/// Single-row equivalent of [`record_range`] for a variable-width batch of
/// `values` all judged against the same scalar `limit` (used by DC single-node
/// exit superposition), matching [`BatchRecorder`] bit-for-bit.
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_row_uniform_limit(
    kept: RowKept<'_>,
    names: &mut Names,
    row: usize,
    values: &[f64],
    limit: f64,
    first: i64,
    current_buf: &mut Vec<f64>,
    limit_buf: &mut Vec<f64>,
) -> Result<(), Raised> {
    let columns = values.len();
    if columns == 0 {
        return Err(Raised::Value(
            "zero-size array to reduction operation maximum which has no identity".to_string(),
        ));
    }
    if first < 0 || first.checked_add(columns as i64 - 1).is_none() {
        return Err(Raised::Value(
            "columns past what an int64 names".to_string(),
        ));
    }
    if row >= names.len() {
        return Err(Raised::Index(format!(
            "index {row} is out of bounds for axis 0 with size {}",
            names.len()
        )));
    }
    current_buf.clear();
    limit_buf.clear();
    current_buf.reserve(columns.saturating_sub(current_buf.capacity()));
    limit_buf.reserve(columns.saturating_sub(limit_buf.capacity()));
    for &v in values {
        current_buf.push(converted(v, limit));
        limit_buf.push(limit);
    }
    let grown = 1.0 + ROUNDING;
    let most = max(current_buf).unwrap_or(f64::NEG_INFINITY);
    let column = (0..columns)
        .find(|&c| current_buf[c] * grown >= most)
        .unwrap_or(0);
    let (chosen, measured) = (current_buf[column], values[column]);
    if chosen > *kept.key * grown && measured > 0.0 {
        *kept.key = chosen;
        *kept.value = measured;
        *kept.limit = limit;
        *kept.by = first + column as i64;
    }
    names.add_row(row, current_buf, values, limit_buf, first)
}

/// worst.py's `record` of one kind of row: each row's figures, `value` a
/// row each and a column for each state, condition, set of resistances,
/// exit and figure from `first` on, against `limits`, a row each whose
/// columns repeat across `value`'s (NumPy's `tile`), kept where one is the
/// most yet: of the columns, the first within `ROUNDING` of the most, and
/// only where it is more than what was kept beyond rounding. A limit of 0
/// is of a layer that no source limits, whose values are compared; NaN, of
/// a figure that doesn't apply. Every figure goes to `names` too. Refuses,
/// as NumPy raised it, figures of no column, limits whose columns don't
/// repeat across the figures', and rows that the kept or the names don't
/// have.
pub fn record(
    kept: Kept<'_>,
    names: &mut Names,
    value: Matrix<'_>,
    limits: Matrix<'_>,
    first: i64,
) -> Result<(), Raised> {
    record_range(kept, names, 0, value, limits, first)
}

/// As [`record`], recording into rows `row_start..row_start + value.rows` of
/// `names`, with `kept` holding the matching sub-slices of length `value.rows`.
pub fn record_range(
    kept: Kept<'_>,
    names: &mut Names,
    row_start: usize,
    value: Matrix<'_>,
    limits: Matrix<'_>,
    first: i64,
) -> Result<(), Raised> {
    if !value.whole() || !limits.whole() {
        return Err(Raised::Value(
            "figures or limits whose values aren't their rows' and columns'".to_string(),
        ));
    }
    let rows = value.rows;
    if rows == 0 {
        return Ok(());
    }
    let columns = value.columns;
    if limits.columns == 0 {
        // The Python's `value.shape[1] // limits.shape[1]`.
        return Err(Raised::ZeroDivision(
            "integer division or modulo by zero".to_string(),
        ));
    }
    if columns == 0 {
        return Err(Raised::Value(
            "zero-size array to reduction operation maximum which has no identity".to_string(),
        ));
    }
    if first < 0 || first.checked_add(columns as i64 - 1).is_none() {
        return Err(Raised::Value(
            "columns past what an int64 names".to_string(),
        ));
    }
    // NumPy broadcasts a single row of limits to every row.
    let limit_rows = limits.rows;
    if !columns.is_multiple_of(limits.columns) || (limit_rows != rows && limit_rows != 1) {
        return Err(Raised::Value(format!(
            "limits of {limit_rows} rows and {} columns for figures of {rows} rows and \
             {columns} columns",
            limits.columns
        )));
    }
    for (name, length) in [
        ("key", kept.key.len()),
        ("value", kept.value.len()),
        ("limit", kept.limit.len()),
        ("by", kept.by.len()),
    ] {
        if length != rows {
            return Err(Raised::Value(format!(
                "{length} kept {name}s for {rows} rows"
            )));
        }
    }
    let Some(row_end) = row_start.checked_add(rows) else {
        return Err(Raised::Index(format!(
            "index {row_start} is out of bounds for axis 0 with size {}",
            names.len()
        )));
    };
    if names.len() < row_end {
        return Err(Raised::Index(format!(
            "index {} is out of bounds for axis 0 with size {}",
            row_start.max(names.len()),
            names.len()
        )));
    }
    let limit_of =
        |r: usize, c: usize| limits.at(if limit_rows == 1 { 0 } else { r }, c % limits.columns);
    let total = rows
        .checked_mul(columns)
        .ok_or_else(|| Raised::Memory("record_range buffer size overflow".to_string()))?;
    let mut current = Vec::new();
    current.try_reserve_exact(total).map_err(|_| {
        Raised::Memory(format!(
            "Unable to allocate {} for an array with shape ({rows}, {columns}) and data type \
             float64",
            size_to_string(total as u128 * 8),
        ))
    })?;
    let mut limit = Vec::new();
    limit.try_reserve_exact(total).map_err(|_| {
        Raised::Memory(format!(
            "Unable to allocate {} for an array with shape ({rows}, {columns}) and data type \
             float64",
            size_to_string(total as u128 * 8),
        ))
    })?;
    for r in 0..rows {
        for c in 0..columns {
            let (v, l) = (value.at(r, c), limit_of(r, c));
            current.push(converted(v, l));
            limit.push(l);
        }
    }
    let current = Matrix {
        values: &current,
        rows,
        columns,
    };
    let limit = Matrix {
        values: &limit,
        rows,
        columns,
    };
    let grown = 1.0 + ROUNDING;
    for r in 0..rows {
        // NumPy's `max` of the row: NaN where any figure is.
        let most = max(current.row(r)).unwrap_or(f64::NEG_INFINITY);
        let column = (0..columns)
            .find(|&c| current.at(r, c) * grown >= most)
            .unwrap_or(0);
        let (chosen, measured) = (current.at(r, column), value.at(r, column));
        if chosen > kept.key[r] * grown && measured > 0.0 {
            kept.key[r] = chosen;
            kept.value[r] = measured;
            kept.limit[r] = limit.at(r, column);
            kept.by[r] = first + column as i64;
        }
    }
    names.add_range(row_start, current, value, limit, first)
}

#[derive(Clone, Copy, Debug)]
struct BatchEntry {
    col: usize,
    current: f64,
    value: f64,
    limit: f64,
}

#[derive(Clone, Debug)]
struct BatchRow {
    first_col: Option<BatchEntry>,
    has_nan: bool,
    most: f64,
    band: VecDeque<BatchEntry>,
}

/// Full-batch-exact streaming recorder for [`record`] across chunked column
/// batches: streams each chunk into [`Names::add`] left-to-right while tracking
/// each row's column-0 fallback, NaN presence, running maximum, and strict
/// running-maximum `ROUNDING` candidate band so [`BatchRecorder::finish`]
/// matches unchunked [`record`] bit-for-bit.
pub struct BatchRecorder<'a> {
    rows: usize,
    limits: Matrix<'a>,
    first: i64,
    pushed: usize,
    state: Vec<BatchRow>,
}

impl<'a> BatchRecorder<'a> {
    /// Creates a recorder for `rows` rows against repeating `limits`, whose
    /// columns begin at logical `by` index `first`.
    pub fn new(rows: usize, limits: Matrix<'a>, first: i64) -> Result<Self, Raised> {
        if !limits.whole() {
            return Err(Raised::Value(
                "figures or limits whose values aren't their rows' and columns'".to_string(),
            ));
        }
        if rows == 0 {
            return Ok(Self {
                rows: 0,
                limits,
                first,
                pushed: 0,
                state: Vec::new(),
            });
        }
        if limits.columns == 0 {
            return Err(Raised::ZeroDivision(
                "integer division or modulo by zero".to_string(),
            ));
        }
        if first < 0 {
            return Err(Raised::Value(
                "columns past what an int64 names".to_string(),
            ));
        }
        if limits.rows != rows && limits.rows != 1 {
            return Err(Raised::Value(format!(
                "limits of {} rows and {} columns for figures of {rows} rows",
                limits.rows, limits.columns
            )));
        }
        let mut state = Vec::new();
        state.try_reserve_exact(rows).map_err(|_| {
            Raised::Memory(format!(
                "Unable to allocate batch recorder state for {rows} rows"
            ))
        })?;
        state.resize(
            rows,
            BatchRow {
                first_col: None,
                has_nan: false,
                most: f64::NEG_INFINITY,
                band: VecDeque::new(),
            },
        );
        Ok(Self {
            rows,
            limits,
            first,
            pushed: 0,
            state,
        })
    }

    /// Streams the next chunk of columns (`value`: `rows × chunk_columns`) into
    /// `names` and updates each row's full-batch selection state.
    pub fn push(&mut self, names: &mut Names, value: Matrix<'_>) -> Result<(), Raised> {
        if !value.whole() || value.rows != self.rows {
            return Err(Raised::Value(
                "figures or limits whose values aren't their rows' and columns'".to_string(),
            ));
        }
        if self.rows == 0 || value.columns == 0 {
            return Ok(());
        }
        let columns = value.columns;
        let next_pushed = self
            .pushed
            .checked_add(columns)
            .ok_or_else(|| Raised::Value("columns past what an int64 names".to_string()))?;
        let last_offset = i64::try_from(next_pushed - 1)
            .map_err(|_| Raised::Value("columns past what an int64 names".to_string()))?;
        if self.first.checked_add(last_offset).is_none() {
            return Err(Raised::Value(
                "columns past what an int64 names".to_string(),
            ));
        }
        if names.len() < self.rows {
            return Err(Raised::Index(format!(
                "index {} is out of bounds for axis 0 with size {}",
                names.len(),
                names.len()
            )));
        }
        let total = self.rows.checked_mul(columns).ok_or_else(|| {
            Raised::Memory("batch recorder chunk buffer size overflow".to_string())
        })?;
        let mut current = Vec::new();
        current.try_reserve_exact(total).map_err(|_| {
            Raised::Memory(format!(
                "Unable to allocate {} for an array with shape ({}, {columns}) and data type \
                 float64",
                size_to_string(total as u128 * 8),
                self.rows
            ))
        })?;
        let mut limit = Vec::new();
        limit.try_reserve_exact(total).map_err(|_| {
            Raised::Memory(format!(
                "Unable to allocate {} for an array with shape ({}, {columns}) and data type \
                 float64",
                size_to_string(total as u128 * 8),
                self.rows
            ))
        })?;
        let limit_rows = self.limits.rows;
        let limit_cols = self.limits.columns;
        let limit_of = |r: usize, c: usize| {
            self.limits
                .at(if limit_rows == 1 { 0 } else { r }, c % limit_cols)
        };
        for r in 0..self.rows {
            for local_c in 0..columns {
                let col = self.pushed + local_c;
                let (v, l) = (value.at(r, local_c), limit_of(r, col));
                current.push(converted(v, l));
                limit.push(l);
            }
        }
        let chunk_first = self.first + self.pushed as i64;
        names.add_range(
            0,
            Matrix {
                values: &current,
                rows: self.rows,
                columns,
            },
            value,
            Matrix {
                values: &limit,
                rows: self.rows,
                columns,
            },
            chunk_first,
        )?;
        let grown = 1.0 + ROUNDING;
        for r in 0..self.rows {
            let row = &mut self.state[r];
            for local_c in 0..columns {
                let col = self.pushed + local_c;
                let idx = r * columns + local_c;
                let cur = current[idx];
                let val = value.values[idx];
                let lim = limit[idx];
                if row.first_col.is_none() {
                    row.first_col = Some(BatchEntry {
                        col,
                        current: cur,
                        value: val,
                        limit: lim,
                    });
                }
                if cur.is_nan() {
                    row.has_nan = true;
                } else if cur > row.most {
                    row.most = cur;
                    row.band.push_back(BatchEntry {
                        col,
                        current: cur,
                        value: val,
                        limit: lim,
                    });
                    while let Some(front) = row.band.front() {
                        if front.current * grown < row.most {
                            row.band.pop_front();
                        } else {
                            break;
                        }
                    }
                }
            }
        }
        self.pushed = next_pushed;
        Ok(())
    }

    /// Commits each row's full-batch winner into `kept` using `worst::record`'s
    /// exact `ROUNDING`, `NaN`, and empty-band fallback semantics.
    pub fn finish(self, kept: Kept<'_>) -> Result<(), Raised> {
        if self.rows == 0 {
            return Ok(());
        }
        if self.pushed == 0 {
            return Err(Raised::Value(
                "zero-size array to reduction operation maximum which has no identity".to_string(),
            ));
        }
        if !self.pushed.is_multiple_of(self.limits.columns) {
            return Err(Raised::Value(format!(
                "limits of {} rows and {} columns for figures of {} rows and {} columns",
                self.limits.rows, self.limits.columns, self.rows, self.pushed
            )));
        }
        for (name, length) in [
            ("key", kept.key.len()),
            ("value", kept.value.len()),
            ("limit", kept.limit.len()),
            ("by", kept.by.len()),
        ] {
            if length != self.rows {
                return Err(Raised::Value(format!(
                    "{length} kept {name}s for {} rows",
                    self.rows
                )));
            }
        }
        let grown = 1.0 + ROUNDING;
        for (r, row) in self.state.iter().enumerate() {
            let first_entry = row.first_col.as_ref().expect("pushed > 0");
            let chosen = if row.has_nan {
                first_entry
            } else {
                match row.band.front() {
                    Some(front) if front.current * grown >= row.most => front,
                    _ => first_entry,
                }
            };
            if chosen.current > kept.key[r] * grown && chosen.value > 0.0 {
                kept.key[r] = chosen.current;
                kept.value[r] = chosen.value;
                kept.limit[r] = chosen.limit;
                kept.by[r] = self.first + chosen.col as i64;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "worst_tests.rs"]
mod tests;
